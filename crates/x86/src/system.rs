//! Segment loading, far control transfers, interrupt and exception delivery.

use crate::flags::*;
use crate::*;

#[derive(Clone, Copy)]
pub(crate) struct Desc {
    lo: u32,
    hi: u32,
    /// Linear address of the descriptor.
    addr: u32,
}

impl Desc {
    fn attr(&self) -> u16 {
        ((self.hi >> 8) & 0xF0FF) as u16
    }
    fn base(&self) -> u32 {
        (self.lo >> 16) | ((self.hi & 0xFF) << 16) | (self.hi & 0xFF00_0000)
    }
    fn limit(&self) -> u32 {
        let l = (self.lo & 0xFFFF) | (self.hi & 0x000F_0000);
        if self.hi & 0x0080_0000 != 0 {
            (l << 12) | 0xFFF
        } else {
            l
        }
    }
    fn present(&self) -> bool {
        self.hi & 0x8000 != 0
    }
    fn dpl(&self) -> u8 {
        (self.hi >> 13) as u8 & 3
    }
    /// S bit set: a code or data segment.
    fn is_segment(&self) -> bool {
        self.hi & 0x1000 != 0
    }
    fn typ(&self) -> u8 {
        (self.hi >> 8) as u8 & 0xF
    }
    fn is_code(&self) -> bool {
        self.is_segment() && self.typ() & 8 != 0
    }
    fn is_conforming(&self) -> bool {
        self.is_code() && self.typ() & 4 != 0
    }
    fn readable(&self) -> bool {
        !self.is_code() || self.typ() & 2 != 0
    }
    fn writable_data(&self) -> bool {
        self.is_segment() && !self.is_code() && self.typ() & 2 != 0
    }
    fn segment(&self, selector: u16) -> Segment {
        Segment {
            selector,
            base: self.base(),
            limit: self.limit(),
            attr: self.attr(),
        }
    }
    fn gate_offset(&self) -> u32 {
        (self.lo & 0xFFFF) | (self.hi & 0xFFFF_0000)
    }
    fn gate_selector(&self) -> u16 {
        (self.lo >> 16) as u16
    }
}

/// Error code referring to a selector.
fn sel_code(selector: u16) -> u32 {
    u32::from(selector & 0xFFFC)
}

fn null(selector: u16) -> bool {
    selector & 0xFFFC == 0
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Source {
    /// INT n, INT3, INTO.
    Software,
    /// An exception or external interrupt.
    Hardware,
}

fn contributory(v: u8) -> bool {
    matches!(v, 0 | 10..=13)
}

impl Cpu {
    fn descriptor_address(&self, selector: u16) -> Option<u32> {
        let (base, limit) = if selector & 4 != 0 {
            if !self.ldtr.present() {
                return None;
            }
            (self.ldtr.base, self.ldtr.limit)
        } else {
            (self.gdtr.base, self.gdtr.limit)
        };
        let off = u32::from(selector & 0xFFF8);
        (off + 7 <= limit).then(|| base.wrapping_add(off))
    }

    /// Read a GDT/LDT descriptor; a selector outside the table raises `vector`.
    pub(crate) fn descriptor<B: Bus>(&mut self, bus: &mut B, selector: u16, vector: u8) -> R<Desc> {
        let Some(addr) = self.descriptor_address(selector) else {
            return Err(Fault::Exception(vector, Some(sel_code(selector))));
        };
        let lo = self.read_sys(bus, addr, 4)?;
        let hi = self.read_sys(bus, addr.wrapping_add(4), 4)?;
        Ok(Desc { lo, hi, addr })
    }

    fn set_accessed<B: Bus>(&mut self, bus: &mut B, d: &mut Desc) -> R<()> {
        if d.hi & 0x100 == 0 {
            d.hi |= 0x100;
            self.write_sys(bus, d.addr.wrapping_add(5), 1, (d.hi >> 8) & 0xFF)?;
        }
        Ok(())
    }

    fn load_real(&mut self, seg: usize, selector: u16) {
        self.touch_segs();
        let s = &mut self.segs[seg];
        s.selector = selector;
        s.base = u32::from(selector) << 4;
        // The cached limit and size stay (big real mode).
        if !s.present() {
            s.attr = 0x0093;
            s.limit = 0xFFFF;
        }
    }

    /// Load a data or stack segment register (MOV, POP, LxS).
    pub(crate) fn load_seg<B: Bus>(&mut self, bus: &mut B, seg: usize, selector: u16) -> R<()> {
        if !self.pe() {
            self.load_real(seg, selector);
            return Ok(());
        }
        let code = sel_code(selector);
        let rpl = selector as u8 & 3;
        if seg == SS {
            if null(selector) {
                return Err(gp(0));
            }
            let mut d = self.descriptor(bus, selector, GP)?;
            if rpl != self.cpl || !d.writable_data() || d.dpl() != self.cpl {
                return Err(gp(code));
            }
            if !d.present() {
                return Err(Fault::Exception(SSF, Some(code)));
            }
            self.set_accessed(bus, &mut d)?;
            self.touch_segs();
            self.segs[SS] = d.segment(selector);
            return Ok(());
        }
        if null(selector) {
            self.touch_segs();
            self.segs[seg] = Segment {
                selector,
                base: 0,
                limit: 0,
                attr: 0,
            };
            return Ok(());
        }
        let mut d = self.descriptor(bus, selector, GP)?;
        if !d.is_segment() || !d.readable() || (!d.is_conforming() && d.dpl() < self.cpl.max(rpl)) {
            return Err(gp(code));
        }
        if !d.present() {
            return Err(Fault::Exception(NP, Some(code)));
        }
        self.set_accessed(bus, &mut d)?;
        self.touch_segs();
        self.segs[seg] = d.segment(selector);
        Ok(())
    }

    /// Commit a new CS from a validated code descriptor.
    fn load_cs<B: Bus>(&mut self, bus: &mut B, selector: u16, mut d: Desc, cpl: u8) -> R<()> {
        self.set_accessed(bus, &mut d)?;
        self.touch_segs();
        self.segs[CS] = d.segment((selector & !3) | u16::from(cpl));
        self.touch_segs();
        self.cpl = cpl;
        Ok(())
    }

    fn set_eip(&mut self, eip: u32, ext: u32) -> R<()> {
        if eip > self.segs[CS].limit {
            return Err(gp(ext));
        }
        self.eip = eip;
        Ok(())
    }

    /// Far JMP (`call` false) or far CALL.
    pub(crate) fn far_transfer<B: Bus>(
        &mut self,
        bus: &mut B,
        selector: u16,
        offset: u32,
        size: u8,
        call: bool,
    ) -> R<()> {
        let ret_cs = u32::from(self.segs[CS].selector);
        let ret_eip = self.eip;
        if !self.pe() {
            if call {
                self.push(bus, size, ret_cs)?;
                self.push(bus, size, ret_eip)?;
            }
            self.load_real(CS, selector);
            return self.set_eip(offset, 0);
        }
        if null(selector) {
            return Err(gp(0));
        }
        let d = self.descriptor(bus, selector, GP)?;
        let code = sel_code(selector);
        let rpl = selector as u8 & 3;
        if d.is_code() {
            let ok = if d.is_conforming() {
                d.dpl() <= self.cpl
            } else {
                rpl <= self.cpl && d.dpl() == self.cpl
            };
            if !ok {
                return Err(gp(code));
            }
            if !d.present() {
                return Err(Fault::Exception(NP, Some(code)));
            }
            if call {
                self.push(bus, size, ret_cs)?;
                self.push(bus, size, ret_eip)?;
            }
            let cpl = self.cpl;
            self.load_cs(bus, selector, d, cpl)?;
            return self.set_eip(offset, 0);
        }
        if d.is_segment() {
            return Err(gp(code));
        }
        match d.typ() {
            4 | 12 => self.call_gate(bus, selector, d, call),
            1 | 3 | 5 | 9 | 11 => Err(Fault::Unimpl(
                format!("task switch via far transfer to {selector:#06x}").into(),
            )),
            _ => Err(gp(code)),
        }
    }

    fn call_gate<B: Bus>(&mut self, bus: &mut B, gate_sel: u16, gate: Desc, call: bool) -> R<()> {
        let rpl = gate_sel as u8 & 3;
        if gate.dpl() < self.cpl || gate.dpl() < rpl {
            return Err(gp(sel_code(gate_sel)));
        }
        if !gate.present() {
            return Err(Fault::Exception(NP, Some(sel_code(gate_sel))));
        }
        let size: u8 = if gate.typ() == 12 { 4 } else { 2 };
        let selector = gate.gate_selector();
        let offset = if size == 4 {
            gate.gate_offset()
        } else {
            gate.gate_offset() & 0xFFFF
        };
        let params = gate.hi & 0x1F;
        if null(selector) {
            return Err(gp(0));
        }
        let d = self.descriptor(bus, selector, GP)?;
        let code = sel_code(selector);
        if !d.is_code() || d.dpl() > self.cpl {
            return Err(gp(code));
        }
        if !d.present() {
            return Err(Fault::Exception(NP, Some(code)));
        }
        let ret_cs = u32::from(self.segs[CS].selector);
        let ret_eip = self.eip;
        if !d.is_conforming() && d.dpl() < self.cpl {
            if !call {
                return Err(gp(code));
            }
            let old_ss = u32::from(self.segs[SS].selector);
            let old_sp = self.regs[ESP];
            let old_mask = self.sp_mask();
            let mut values = [0u32; 31];
            for i in 0..params {
                let off = (old_sp.wrapping_add(i * u32::from(size))) & old_mask;
                values[i as usize] = self.read_mem(bus, SS, off, size)?;
            }
            let new_cpl = d.dpl();
            self.switch_stack(bus, new_cpl, 0)?;
            self.touch_segs();
            self.cpl = new_cpl;
            self.push(bus, size, old_ss)?;
            self.push(bus, size, old_sp)?;
            for i in (0..params).rev() {
                self.push(bus, size, values[i as usize])?;
            }
            self.push(bus, size, ret_cs)?;
            self.push(bus, size, ret_eip)?;
            self.load_cs(bus, selector, d, new_cpl)?;
        } else {
            if call {
                self.push(bus, size, ret_cs)?;
                self.push(bus, size, ret_eip)?;
            }
            let cpl = self.cpl;
            self.load_cs(bus, selector, d, cpl)?;
        }
        self.set_eip(offset, 0)
    }

    /// Load SS:ESP for privilege level `level` from the current TSS.
    fn switch_stack<B: Bus>(&mut self, bus: &mut B, level: u8, ext: u32) -> R<()> {
        let tr = self.tr;
        let ts = |c: u32| Fault::Exception(TS, Some(c | ext));
        let tr_code = sel_code(tr.selector);
        let wide = tr.attr & 8 != 0;
        let (sp_off, ss_off, size) = if wide {
            (4 + 8 * u32::from(level), 8 + 8 * u32::from(level), 4u8)
        } else {
            (2 + 4 * u32::from(level), 4 + 4 * u32::from(level), 2u8)
        };
        if !tr.present() || ss_off + 1 > tr.limit {
            return Err(ts(tr_code));
        }
        let sp = self.read_sys(bus, tr.base.wrapping_add(sp_off), size)?;
        let ss = self.read_sys(bus, tr.base.wrapping_add(ss_off), 2)? as u16;
        if null(ss) {
            return Err(ts(0));
        }
        let code = sel_code(ss);
        let mut d = self.descriptor(bus, ss, TS)?;
        if ss as u8 & 3 != level || d.dpl() != level || !d.writable_data() {
            return Err(ts(code));
        }
        if !d.present() {
            return Err(Fault::Exception(SSF, Some(code | ext)));
        }
        self.set_accessed(bus, &mut d)?;
        self.touch_segs();
        self.segs[SS] = d.segment(ss);
        self.regs[ESP] = sp;
        Ok(())
    }

    /// Null out data segments the outer privilege level may not use.
    fn drop_inner_segments(&mut self) {
        for seg in [ES, DS, FS, GS] {
            let s = self.segs[seg];
            let conforming_code = s.attr & 0x1C == 0x1C;
            if !conforming_code && s.dpl() < self.cpl {
                self.touch_segs();
                self.segs[seg] = Segment {
                    selector: 0,
                    base: 0,
                    limit: 0,
                    attr: 0,
                };
            }
        }
    }

    /// Validate a return CS selector for RET/IRET.
    fn return_descriptor<B: Bus>(&mut self, bus: &mut B, selector: u16) -> R<Desc> {
        let code = sel_code(selector);
        let rpl = selector as u8 & 3;
        if null(selector) {
            return Err(gp(0));
        }
        let d = self.descriptor(bus, selector, GP)?;
        let ok = d.is_code()
            && rpl >= self.cpl
            && if d.is_conforming() {
                d.dpl() <= rpl
            } else {
                d.dpl() == rpl
            };
        if !ok {
            return Err(gp(code));
        }
        if !d.present() {
            return Err(Fault::Exception(NP, Some(code)));
        }
        Ok(d)
    }

    /// Finish a return to an outer level. SS:ESP were popped at the inner level.
    fn return_outer<B: Bus>(
        &mut self,
        bus: &mut B,
        sp: u32,
        ss: u16,
        size: u8,
        release: u32,
    ) -> R<()> {
        self.load_seg(bus, SS, ss)?;
        if size == 4 {
            self.regs[ESP] = sp;
        } else {
            self.regs[ESP] = (self.regs[ESP] & 0xFFFF_0000) | sp;
        }
        let new_sp = self.regs[ESP].wrapping_add(release);
        self.set_sp(new_sp);
        self.drop_inner_segments();
        Ok(())
    }

    /// Pop the outer SS:ESP while still at the inner privilege level.
    fn pop_outer_stack<B: Bus>(&mut self, bus: &mut B, size: u8) -> R<(u32, u16)> {
        let sp = self.pop(bus, size)?;
        let ss = self.pop(bus, size)? as u16;
        Ok((sp, ss))
    }

    pub(crate) fn far_return<B: Bus>(&mut self, bus: &mut B, size: u8, release: u32) -> R<()> {
        let eip = self.pop(bus, size)?;
        let selector = self.pop(bus, size)? as u16;
        if !self.pe() {
            self.load_real(CS, selector);
            let sp = self.regs[ESP].wrapping_add(release);
            self.set_sp(sp);
            return self.set_eip(eip, 0);
        }
        let d = self.return_descriptor(bus, selector)?;
        let rpl = selector as u8 & 3;
        let sp = self.regs[ESP].wrapping_add(release);
        self.set_sp(sp);
        let outer = if rpl > self.cpl {
            Some(self.pop_outer_stack(bus, size)?)
        } else {
            None
        };
        self.load_cs(bus, selector, d, rpl)?;
        if let Some((sp, ss)) = outer {
            self.return_outer(bus, sp, ss, size, release)?;
        }
        self.set_eip(eip, 0)
    }

    /// EFLAGS bits POPF/IRET may change at the current privilege level.
    pub(crate) fn flags_mask(&self) -> u32 {
        let mut m = STATUS | TF | DF | NT | AC | ID;
        let iopl = ((self.eflags & IOPL) >> 12) as u8;
        if !self.pe() || self.cpl <= iopl {
            m |= IF;
        }
        if !self.pe() || self.cpl == 0 {
            m |= IOPL;
        }
        m
    }

    pub(crate) fn write_flags(&mut self, value: u32, mut mask: u32, size: u8) {
        if size == 2 {
            mask &= 0xFFFF;
        }
        self.eflags = (self.eflags & !mask) | (value & mask) | 2;
    }

    pub(crate) fn iret<B: Bus>(&mut self, bus: &mut B, size: u8) -> R<()> {
        if self.pe() && self.eflags & NT != 0 {
            return Err(Fault::Unimpl("IRET task return (EFLAGS.NT)".into()));
        }
        let eip = self.pop(bus, size)?;
        let selector = self.pop(bus, size)? as u16;
        let new_flags = self.pop(bus, size)?;
        if !self.pe() {
            let mask = self.flags_mask();
            self.load_real(CS, selector);
            self.write_flags(new_flags, mask, size);
            self.eflags &= !RF;
            return self.set_eip(eip, 0);
        }
        if size == 4 && new_flags & VM != 0 && self.cpl == 0 {
            return Err(Fault::Unimpl("IRET to virtual-8086 mode".into()));
        }
        let d = self.return_descriptor(bus, selector)?;
        let rpl = selector as u8 & 3;
        let mask = self.flags_mask();
        let outer = if rpl > self.cpl {
            Some(self.pop_outer_stack(bus, size)?)
        } else {
            None
        };
        self.load_cs(bus, selector, d, rpl)?;
        if let Some((sp, ss)) = outer {
            self.return_outer(bus, sp, ss, size, 0)?;
        }
        self.write_flags(new_flags, mask, size);
        self.eflags &= !RF;
        self.set_eip(eip, 0)
    }

    /// Transfer control through the IVT or IDT.
    pub(crate) fn interrupt<B: Bus>(
        &mut self,
        bus: &mut B,
        vector: u8,
        error: Option<u32>,
        source: Source,
    ) -> R<()> {
        let v = u32::from(vector);
        if !self.pe() {
            if v * 4 + 3 > self.idtr.limit {
                return Err(gp(0));
            }
            let entry = self.idtr.base.wrapping_add(v * 4);
            let offset = self.read_sys(bus, entry, 2)?;
            let selector = self.read_sys(bus, entry.wrapping_add(2), 2)? as u16;
            let (flags, cs, ip) = (self.eflags, u32::from(self.segs[CS].selector), self.eip);
            self.push(bus, 2, flags)?;
            self.push(bus, 2, cs)?;
            self.push(bus, 2, ip)?;
            self.eflags &= !(IF | TF | AC | RF);
            self.load_real(CS, selector);
            return self.set_eip(offset, 0);
        }
        if self.eflags & VM != 0 {
            return Err(Fault::Unimpl("interrupt from virtual-8086 mode".into()));
        }
        let ext = u32::from(source == Source::Hardware);
        let idt_code = v * 8 + 2 + ext;
        if v * 8 + 7 > self.idtr.limit {
            return Err(gp(idt_code));
        }
        let at = self.idtr.base.wrapping_add(v * 8);
        let lo = self.read_sys(bus, at, 4)?;
        let hi = self.read_sys(bus, at.wrapping_add(4), 4)?;
        let gate = Desc { lo, hi, addr: at };
        if gate.is_segment() || !matches!(gate.typ(), 5 | 6 | 7 | 14 | 15) {
            return Err(gp(idt_code));
        }
        if source == Source::Software && gate.dpl() < self.cpl {
            return Err(gp(idt_code));
        }
        if !gate.present() {
            return Err(Fault::Exception(NP, Some(idt_code)));
        }
        if gate.typ() == 5 {
            return Err(Fault::Unimpl(
                format!("task gate for vector {vector:#04x}").into(),
            ));
        }
        let size: u8 = if gate.typ() & 8 != 0 { 4 } else { 2 };
        let interrupt_gate = gate.typ() & 1 == 0;
        let offset = if size == 4 {
            gate.gate_offset()
        } else {
            gate.gate_offset() & 0xFFFF
        };

        let selector = gate.gate_selector();
        if null(selector) {
            return Err(gp(ext));
        }
        let code = sel_code(selector) + ext;
        let d = {
            let Some(_) = self.descriptor_address(selector) else {
                return Err(gp(code));
            };
            self.descriptor(bus, selector, GP)?
        };
        if !d.is_code() || d.dpl() > self.cpl {
            return Err(gp(code));
        }
        if !d.present() {
            return Err(Fault::Exception(NP, Some(code)));
        }

        let flags = self.eflags;
        let old_cs = u32::from(self.segs[CS].selector);
        let old_eip = self.eip;
        let inner = !d.is_conforming() && d.dpl() < self.cpl;
        let new_cpl = if inner { d.dpl() } else { self.cpl };
        if inner {
            let old_ss = u32::from(self.segs[SS].selector);
            let old_sp = self.regs[ESP];
            self.switch_stack(bus, new_cpl, ext)?;
            self.touch_segs();
            self.cpl = new_cpl;
            self.push(bus, size, old_ss)?;
            self.push(bus, size, old_sp)?;
        }
        self.push(bus, size, flags)?;
        self.push(bus, size, old_cs)?;
        self.push(bus, size, old_eip)?;
        if let Some(e) = error {
            self.push(bus, size, e)?;
        }
        self.load_cs(bus, selector, d, new_cpl)?;
        self.set_eip(offset, ext)?;
        self.eflags &= !(TF | NT | RF | VM);
        if interrupt_gate {
            self.eflags &= !IF;
        }
        Ok(())
    }

    /// Deliver an exception, escalating to double and triple fault.
    pub(crate) fn exception<B: Bus>(
        &mut self,
        bus: &mut B,
        mut vector: u8,
        mut error: Option<u32>,
    ) -> Option<Exit> {
        self.last_exception = Some((vector, error, self.eip));
        loop {
            // Real mode pushes no error codes.
            let code = if self.pe() { error } else { None };
            let snap = self.snapshot();
            match self.interrupt(bus, vector, code, Source::Hardware) {
                Ok(()) => return None,
                Err(Fault::Unimpl(what)) => {
                    self.restore(&snap);
                    return Some(self.unimplemented(format!(
                        "{what} (delivering exception {vector}, error {error:x?}, CR2={:08x})",
                        self.cr2
                    )));
                }
                Err(Fault::Exception(second, second_code)) => {
                    self.restore(&snap);
                    if vector == DFAULT {
                        self.shutdown = true;
                        return Some(Exit::Shutdown);
                    }
                    let double = (contributory(vector) && contributory(second))
                        || (vector == PFAULT && (second == PFAULT || contributory(second)));
                    if double {
                        vector = DFAULT;
                        error = Some(0);
                    } else {
                        vector = second;
                        error = second_code;
                    }
                }
            }
        }
    }

    /// Deliver an interrupt from the interrupt controller.
    pub(crate) fn external_interrupt<B: Bus>(&mut self, bus: &mut B, vector: u8) -> Option<Exit> {
        let snap = self.snapshot();
        match self.interrupt(bus, vector, None, Source::Hardware) {
            Ok(()) => None,
            Err(Fault::Unimpl(what)) => {
                self.restore(&snap);
                Some(self.unimplemented(format!("{what} (hardware interrupt)")))
            }
            Err(Fault::Exception(v, code)) => {
                self.restore(&snap);
                self.exception(bus, v, code)
            }
        }
    }

    pub(crate) fn lldt<B: Bus>(&mut self, bus: &mut B, selector: u16) -> R<()> {
        if null(selector) {
            self.ldtr = Segment {
                selector,
                base: 0,
                limit: 0,
                attr: 0,
            };
            return Ok(());
        }
        let code = sel_code(selector);
        if selector & 4 != 0 {
            return Err(gp(code));
        }
        let d = self.descriptor(bus, selector, GP)?;
        if d.is_segment() || d.typ() != 2 {
            return Err(gp(code));
        }
        if !d.present() {
            return Err(Fault::Exception(NP, Some(code)));
        }
        self.ldtr = d.segment(selector);
        Ok(())
    }

    pub(crate) fn ltr<B: Bus>(&mut self, bus: &mut B, selector: u16) -> R<()> {
        let code = sel_code(selector);
        if null(selector) {
            return Err(gp(0));
        }
        if selector & 4 != 0 {
            return Err(gp(code));
        }
        let mut d = self.descriptor(bus, selector, GP)?;
        if d.is_segment() || !matches!(d.typ(), 1 | 9) {
            return Err(gp(code));
        }
        if !d.present() {
            return Err(Fault::Exception(NP, Some(code)));
        }
        d.hi |= 0x200; // busy
        self.write_sys(bus, d.addr.wrapping_add(5), 1, (d.hi >> 8) & 0xFF)?;
        self.tr = d.segment(selector);
        Ok(())
    }

    /// LAR (`limit` false) and LSL. Returns None when ZF should be cleared.
    pub(crate) fn lar_lsl<B: Bus>(
        &mut self,
        bus: &mut B,
        selector: u16,
        limit: bool,
    ) -> R<Option<u32>> {
        if null(selector) || self.descriptor_address(selector).is_none() {
            return Ok(None);
        }
        let d = self.descriptor(bus, selector, GP)?;
        let rpl = selector as u8 & 3;
        if !d.is_conforming() && (d.dpl() < self.cpl || d.dpl() < rpl) {
            return Ok(None);
        }
        if !d.is_segment() {
            let valid = if limit {
                matches!(d.typ(), 1 | 2 | 3 | 9 | 11)
            } else {
                matches!(d.typ(), 1 | 2 | 3 | 4 | 5 | 9 | 11 | 12)
            };
            if !valid {
                return Ok(None);
            }
        }
        Ok(Some(if limit { d.limit() } else { d.hi & 0x00F0_FF00 }))
    }

    /// VERR / VERW.
    pub(crate) fn verify<B: Bus>(&mut self, bus: &mut B, selector: u16, write: bool) -> R<bool> {
        if null(selector) || self.descriptor_address(selector).is_none() {
            return Ok(false);
        }
        let d = self.descriptor(bus, selector, GP)?;
        let rpl = selector as u8 & 3;
        if !d.is_segment() || (!d.is_conforming() && (d.dpl() < self.cpl || d.dpl() < rpl)) {
            return Ok(false);
        }
        Ok(if write {
            d.writable_data()
        } else {
            d.readable()
        })
    }

    pub(crate) fn sysenter(&mut self) -> R<()> {
        let cs = self.msrs.sysenter_cs as u16;
        if !self.pe() || null(cs) {
            return Err(gp(0));
        }
        self.eflags &= !(VM | IF | RF);
        self.touch_segs();
        self.cpl = 0;
        self.touch_segs();
        self.segs[CS] = Segment {
            selector: cs & !3,
            base: 0,
            limit: 0xFFFF_FFFF,
            attr: 0xC09B,
        };
        self.touch_segs();
        self.segs[SS] = Segment {
            selector: (cs & !3).wrapping_add(8),
            base: 0,
            limit: 0xFFFF_FFFF,
            attr: 0xC093,
        };
        self.regs[ESP] = self.msrs.sysenter_esp;
        self.eip = self.msrs.sysenter_eip;
        Ok(())
    }

    pub(crate) fn sysexit(&mut self) -> R<()> {
        let cs = self.msrs.sysenter_cs as u16;
        if !self.pe() || null(cs) || self.cpl != 0 {
            return Err(gp(0));
        }
        self.touch_segs();
        self.cpl = 3;
        self.touch_segs();
        self.segs[CS] = Segment {
            selector: (cs & !3).wrapping_add(16) | 3,
            base: 0,
            limit: 0xFFFF_FFFF,
            attr: 0xC0FB,
        };
        self.touch_segs();
        self.segs[SS] = Segment {
            selector: (cs & !3).wrapping_add(24) | 3,
            base: 0,
            limit: 0xFFFF_FFFF,
            attr: 0xC0F3,
        };
        self.regs[ESP] = self.regs[ECX];
        self.eip = self.regs[EDX];
        Ok(())
    }
}
