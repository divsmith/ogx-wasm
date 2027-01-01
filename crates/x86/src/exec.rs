//! Instruction fetch, decoding helpers and the one-byte opcode map.

use crate::alu::{self, mask, sext};
use crate::flags::*;
use crate::system::Source;
use crate::*;

/// Decoded prefixes of the current instruction.
#[derive(Clone, Copy)]
pub(crate) struct Insn {
    /// 32-bit operand size.
    pub op32: bool,
    /// 32-bit address size.
    pub addr32: bool,
    pub seg: Option<usize>,
    /// 0, 0xF2 or 0xF3.
    pub rep: u8,
    pub lock: bool,
}

impl Insn {
    /// Operand size in bytes for the non-byte form.
    pub fn v(&self) -> u8 {
        if self.op32 { 4 } else { 2 }
    }
    /// Operand size for opcodes whose low bit selects byte / full.
    pub fn bv(&self, opcode: u8) -> u8 {
        if opcode & 1 == 0 { 1 } else { self.v() }
    }
    pub fn addr_mask(&self) -> u32 {
        if self.addr32 { 0xFFFF_FFFF } else { 0xFFFF }
    }
}

/// The r/m operand of a ModRM byte.
#[derive(Clone, Copy)]
pub(crate) enum Rm {
    Reg(u8),
    Mem(usize, u32),
}

#[derive(Clone, Copy)]
pub(crate) struct ModRm {
    pub reg: u8,
    pub rm: Rm,
}

impl ModRm {
    pub fn mem(&self) -> R<(usize, u32)> {
        match self.rm {
            Rm::Mem(s, o) => Ok((s, o)),
            Rm::Reg(_) => Err(ud()),
        }
    }
}

impl Cpu {
    /// The next `N` code bytes, if they were prefetched.
    #[inline]
    fn prefetched<const N: usize>(&mut self) -> Option<[u8; N]> {
        let at = self.eip.wrapping_sub(self.insn_eip);
        if at + N as u32 > self.code_len {
            return None;
        }
        self.eip = self.eip.wrapping_add(N as u32);
        self.code.get(at as usize..)?.first_chunk().copied()
    }

    #[inline]
    pub(crate) fn fetch8<B: Bus>(&mut self, bus: &mut B) -> R<u8> {
        match self.prefetched() {
            Some([b]) => Ok(b),
            None => self.fetch8_slow(bus),
        }
    }

    #[cold]
    #[inline(never)]
    fn fetch8_slow<B: Bus>(&mut self, bus: &mut B) -> R<u8> {
        if self.eip > self.segs[CS].limit || self.eip.wrapping_sub(self.insn_eip) >= 15 {
            return Err(gp(0));
        }
        let lin = self.segs[CS].base.wrapping_add(self.eip);
        let pa = self.translate(bus, lin, false, self.cpl == 3)?;
        self.eip = self.eip.wrapping_add(1);
        Ok(bus.mem_read(pa, 1) as u8)
    }

    pub(crate) fn fetch16<B: Bus>(&mut self, bus: &mut B) -> R<u16> {
        if let Some(b) = self.prefetched() {
            return Ok(u16::from_le_bytes(b));
        }
        let lo = self.fetch8(bus)?;
        let hi = self.fetch8(bus)?;
        Ok(u16::from_le_bytes([lo, hi]))
    }

    pub(crate) fn fetch32<B: Bus>(&mut self, bus: &mut B) -> R<u32> {
        if let Some(b) = self.prefetched() {
            return Ok(u32::from_le_bytes(b));
        }
        let lo = self.fetch16(bus)?;
        let hi = self.fetch16(bus)?;
        Ok(u32::from(lo) | (u32::from(hi) << 16))
    }

    pub(crate) fn fetch_imm<B: Bus>(&mut self, bus: &mut B, size: u8) -> R<u32> {
        Ok(match size {
            1 => self.fetch8(bus)?.into(),
            2 => self.fetch16(bus)?.into(),
            _ => self.fetch32(bus)?,
        })
    }

    pub(crate) fn fetch_simm8<B: Bus>(&mut self, bus: &mut B) -> R<u32> {
        Ok(self.fetch8(bus)? as i8 as u32)
    }

    pub(crate) fn modrm<B: Bus>(&mut self, bus: &mut B, i: &Insn) -> R<ModRm> {
        let byte = self.fetch8(bus)?;
        let md = byte >> 6;
        let reg = (byte >> 3) & 7;
        let rm = byte & 7;
        if md == 3 {
            return Ok(ModRm {
                reg,
                rm: Rm::Reg(rm),
            });
        }
        let (mut off, mut seg);
        if i.addr32 {
            seg = DS;
            if rm == 4 {
                let sib = self.fetch8(bus)?;
                let index = (sib >> 3) & 7;
                let base = sib & 7;
                off = if index == 4 {
                    0
                } else {
                    self.regs[index as usize] << (sib >> 6)
                };
                if base == 5 && md == 0 {
                    off = off.wrapping_add(self.fetch32(bus)?);
                } else {
                    off = off.wrapping_add(self.regs[base as usize]);
                    if base == 4 || base == 5 {
                        seg = SS;
                    }
                }
            } else if rm == 5 && md == 0 {
                off = self.fetch32(bus)?;
            } else {
                off = self.regs[rm as usize];
                if rm == 5 {
                    seg = SS;
                }
            }
            if md == 1 {
                off = off.wrapping_add(self.fetch_simm8(bus)?);
            } else if md == 2 {
                off = off.wrapping_add(self.fetch32(bus)?);
            }
        } else {
            let r = &self.regs;
            let (b, x, si, di, bp) = (r[EBX], 0u32, r[ESI], r[EDI], r[EBP]);
            (off, seg) = match rm {
                0 => (b.wrapping_add(si), DS),
                1 => (b.wrapping_add(di), DS),
                2 => (bp.wrapping_add(si), SS),
                3 => (bp.wrapping_add(di), SS),
                4 => (si, DS),
                5 => (di, DS),
                6 if md == 0 => (x, DS),
                6 => (bp, SS),
                _ => (b, DS),
            };
            if md == 1 {
                off = off.wrapping_add(self.fetch_simm8(bus)?);
            } else if md == 2 || (md == 0 && rm == 6) {
                off = off.wrapping_add(self.fetch16(bus)?.into());
            }
            off &= 0xFFFF;
        }
        Ok(ModRm {
            reg,
            rm: Rm::Mem(i.seg.unwrap_or(seg), off),
        })
    }

    pub(crate) fn reg(&self, size: u8, n: u8) -> u32 {
        let n = n as usize;
        match size {
            1 if n < 4 => self.regs[n] & 0xFF,
            1 => (self.regs[n - 4] >> 8) & 0xFF,
            2 => self.regs[n] & 0xFFFF,
            _ => self.regs[n],
        }
    }

    pub(crate) fn set_reg(&mut self, size: u8, n: u8, v: u32) {
        let n = n as usize;
        match size {
            1 if n < 4 => self.regs[n] = (self.regs[n] & !0xFF) | (v & 0xFF),
            1 => self.regs[n - 4] = (self.regs[n - 4] & !0xFF00) | ((v & 0xFF) << 8),
            2 => self.regs[n] = (self.regs[n] & !0xFFFF) | (v & 0xFFFF),
            _ => self.regs[n] = v,
        }
    }

    pub(crate) fn read_rm<B: Bus>(&mut self, bus: &mut B, size: u8, rm: Rm) -> R<u32> {
        match rm {
            Rm::Reg(n) => Ok(self.reg(size, n)),
            Rm::Mem(s, o) => self.read_mem(bus, s, o, size),
        }
    }

    /// Read an operand that will be written back.
    pub(crate) fn read_rm_w<B: Bus>(&mut self, bus: &mut B, size: u8, rm: Rm) -> R<u32> {
        match rm {
            Rm::Reg(n) => Ok(self.reg(size, n)),
            Rm::Mem(s, o) => self.read_mem_w(bus, s, o, size),
        }
    }

    pub(crate) fn write_rm<B: Bus>(&mut self, bus: &mut B, size: u8, rm: Rm, v: u32) -> R<()> {
        match rm {
            Rm::Reg(n) => {
                self.set_reg(size, n, v);
                Ok(())
            }
            Rm::Mem(s, o) => self.write_mem(bus, s, o, size, v),
        }
    }

    /// Set EIP for a near branch.
    pub(crate) fn jump(&mut self, i: &Insn, target: u32) -> R<()> {
        let target = if i.op32 { target } else { target & 0xFFFF };
        if target > self.segs[CS].limit {
            return Err(gp(0));
        }
        self.eip = target;
        Ok(())
    }

    pub(crate) fn jump_rel(&mut self, i: &Insn, rel: u32) -> R<()> {
        self.jump(i, self.eip.wrapping_add(rel))
    }

    pub(crate) fn require_cpl0(&self) -> R<()> {
        if self.pe() && self.cpl != 0 {
            Err(gp(0))
        } else {
            Ok(())
        }
    }

    /// I/O privilege check, including the TSS permission bitmap.
    fn check_io<B: Bus>(&mut self, bus: &mut B, port: u16, size: u8) -> R<()> {
        if !self.pe() || u32::from(self.cpl) <= (self.eflags & IOPL) >> 12 {
            return Ok(());
        }
        let tr = self.tr;
        if tr.attr & 8 == 0 || tr.limit < 0x67 {
            return Err(gp(0));
        }
        let map = self.read_sys(bus, tr.base.wrapping_add(0x66), 2)?;
        let byte = map + u32::from(port / 8);
        if byte + 1 > tr.limit {
            return Err(gp(0));
        }
        let bits = self.read_sys(bus, tr.base.wrapping_add(byte), 2)?;
        if (bits >> (port & 7)) & ((1 << size) - 1) != 0 {
            return Err(gp(0));
        }
        Ok(())
    }

    fn port_in<B: Bus>(&mut self, bus: &mut B, port: u16, size: u8) -> R<()> {
        self.check_io(bus, port, size)?;
        let v = bus.io_read(port, size);
        self.set_reg(size, 0, v);
        Ok(())
    }

    fn port_out<B: Bus>(&mut self, bus: &mut B, port: u16, size: u8) -> R<()> {
        self.check_io(bus, port, size)?;
        let v = self.reg(size, 0);
        bus.io_write(port, size, v);
        Ok(())
    }

    /// One iteration of a string instruction. With REP, EIP stays on the instruction until
    /// the count is exhausted, so interrupts and faults see a restartable state.
    fn string<B: Bus>(&mut self, bus: &mut B, i: &Insn, op: u8) -> R<()> {
        let size = i.bv(op);
        let am = i.addr_mask();
        if i.rep != 0 && self.regs[ECX] & am == 0 {
            return Ok(());
        }
        let delta = if self.eflags & DF != 0 {
            (size as u32).wrapping_neg()
        } else {
            size.into()
        };
        let src_seg = i.seg.unwrap_or(DS);
        let si = self.regs[ESI] & am;
        let di = self.regs[EDI] & am;
        let kind = op & 0xFE;
        let mut use_si = false;
        let mut use_di = false;
        let mut compare = false;
        match kind {
            0x6C => {
                // INS
                let port = self.regs[EDX] as u16;
                self.check_io(bus, port, size)?;
                self.probe_write(bus, ES, di, size)?;
                let v = bus.io_read(port, size);
                self.write_mem(bus, ES, di, size, v)?;
                use_di = true;
            }
            0x6E => {
                // OUTS
                let port = self.regs[EDX] as u16;
                self.check_io(bus, port, size)?;
                let v = self.read_mem(bus, src_seg, si, size)?;
                bus.io_write(port, size, v);
                use_si = true;
            }
            0xA4 => {
                let v = self.read_mem(bus, src_seg, si, size)?;
                self.write_mem(bus, ES, di, size, v)?;
                (use_si, use_di) = (true, true);
            }
            0xA6 => {
                let a = self.read_mem(bus, src_seg, si, size)?;
                let b = self.read_mem(bus, ES, di, size)?;
                alu::sub(&mut self.eflags, size, a, b, 0);
                (use_si, use_di, compare) = (true, true, true);
            }
            0xAA => {
                let v = self.reg(size, 0);
                self.write_mem(bus, ES, di, size, v)?;
                use_di = true;
            }
            0xAC => {
                let v = self.read_mem(bus, src_seg, si, size)?;
                self.set_reg(size, 0, v);
                use_si = true;
            }
            _ => {
                // SCAS
                let a = self.reg(size, 0);
                let b = self.read_mem(bus, ES, di, size)?;
                alu::sub(&mut self.eflags, size, a, b, 0);
                (use_di, compare) = (true, true);
            }
        }
        if use_si {
            self.regs[ESI] = (self.regs[ESI] & !am) | (si.wrapping_add(delta) & am);
        }
        if use_di {
            self.regs[EDI] = (self.regs[EDI] & !am) | (di.wrapping_add(delta) & am);
        }
        if i.rep != 0 {
            let count = (self.regs[ECX] & am).wrapping_sub(1) & am;
            self.regs[ECX] = (self.regs[ECX] & !am) | count;
            let stop = compare && (self.eflags & ZF != 0) != (i.rep == 0xF3);
            if count != 0 && !stop {
                self.eip = self.insn_eip;
            }
        }
        Ok(())
    }

    fn software_interrupt<B: Bus>(&mut self, bus: &mut B, vector: u8) -> R<()> {
        self.inhibit_tf = true;
        self.interrupt(bus, vector, None, Source::Software)
    }

    pub(crate) fn exec_one<B: Bus>(&mut self, bus: &mut B) -> R<()> {
        let big = self.segs[CS].big();
        let mut i = Insn {
            op32: big,
            addr32: big,
            seg: None,
            rep: 0,
            lock: false,
        };
        let op = loop {
            let b = self.fetch8(bus)?;
            match b {
                0x26 => i.seg = Some(ES),
                0x2E => i.seg = Some(CS),
                0x36 => i.seg = Some(SS),
                0x3E => i.seg = Some(DS),
                0x64 => i.seg = Some(FS),
                0x65 => i.seg = Some(GS),
                0x66 => i.op32 = !big,
                0x67 => i.addr32 = !big,
                0xF0 => i.lock = true,
                0xF2 | 0xF3 => i.rep = b,
                _ => break b,
            }
        };
        if op == 0x0F {
            return self.exec_0f(bus, i);
        }
        if i.lock {
            self.check_lock(bus, &i, op)?;
        }
        let v = i.v();
        match op {
            // ADD OR ADC SBB AND SUB XOR CMP
            0x00..=0x3F if op & 7 < 6 => {
                let kind = (op >> 3) & 7;
                let size = i.bv(op);
                let store = kind != 7;
                match op & 7 {
                    0 | 1 => {
                        let m = self.modrm(bus, &i)?;
                        let a = if store {
                            self.read_rm_w(bus, size, m.rm)?
                        } else {
                            self.read_rm(bus, size, m.rm)?
                        };
                        let b = self.reg(size, m.reg);
                        let r = alu::group1(&mut self.eflags, kind, size, a, b);
                        if store {
                            self.write_rm(bus, size, m.rm, r)?;
                        }
                    }
                    2 | 3 => {
                        let m = self.modrm(bus, &i)?;
                        let b = self.read_rm(bus, size, m.rm)?;
                        let a = self.reg(size, m.reg);
                        let r = alu::group1(&mut self.eflags, kind, size, a, b);
                        if store {
                            self.set_reg(size, m.reg, r);
                        }
                    }
                    _ => {
                        let b = self.fetch_imm(bus, size)?;
                        let a = self.reg(size, 0);
                        let r = alu::group1(&mut self.eflags, kind, size, a, b);
                        if store {
                            self.set_reg(size, 0, r);
                        }
                    }
                }
            }
            0x06 | 0x0E | 0x16 | 0x1E => {
                let sel = self.segs[(op >> 3) as usize].selector;
                self.push(bus, v, sel.into())?;
            }
            0x07 | 0x17 | 0x1F => {
                let seg = (op >> 3) as usize;
                let sel = self.pop(bus, v)? as u16;
                self.load_seg(bus, seg, sel)?;
                if seg == SS {
                    self.inhibit_irq = true;
                    self.inhibit_tf = true;
                }
            }
            0x27 | 0x2F => self.daa_das(op == 0x2F),
            0x37 | 0x3F => self.aaa_aas(op == 0x3F),
            0x40..=0x4F => {
                let n = op & 7;
                let a = self.reg(v, n);
                let r = alu::incdec(&mut self.eflags, v, a, op >= 0x48);
                self.set_reg(v, n, r);
            }
            0x50..=0x57 => {
                let val = self.reg(v, op & 7);
                self.push(bus, v, val)?;
            }
            0x58..=0x5F => {
                let val = self.pop(bus, v)?;
                self.set_reg(v, op & 7, val);
            }
            0x60 => {
                let sp = self.regs[ESP];
                for n in 0..8 {
                    let val = if n == 4 { sp } else { self.regs[n] };
                    self.push(bus, v, val)?;
                }
            }
            0x61 => {
                for n in (0..8).rev() {
                    let val = self.pop(bus, v)?;
                    if n != 4 {
                        self.set_reg(v, n, val);
                    }
                }
            }
            0x62 => {
                let m = self.modrm(bus, &i)?;
                let (seg, off) = m.mem()?;
                let lower = self.read_mem(bus, seg, off, v)?;
                let upper =
                    self.read_mem(bus, seg, off.wrapping_add(v.into()) & i.addr_mask(), v)?;
                let x = sext(self.reg(v, m.reg), v) as i32;
                if x < sext(lower, v) as i32 || x > sext(upper, v) as i32 {
                    return Err(Fault::Exception(BR, None));
                }
            }
            0x63 => {
                // ARPL
                if !self.pe() {
                    return Err(ud());
                }
                let m = self.modrm(bus, &i)?;
                let dst = self.read_rm_w(bus, 2, m.rm)?;
                let src = self.reg(2, m.reg);
                if dst & 3 < src & 3 {
                    self.write_rm(bus, 2, m.rm, (dst & !3) | (src & 3))?;
                    self.eflags |= ZF;
                } else {
                    self.eflags &= !ZF;
                }
            }
            0x68 => {
                let val = self.fetch_imm(bus, v)?;
                self.push(bus, v, val)?;
            }
            0x6A => {
                let val = self.fetch_simm8(bus)?;
                self.push(bus, v, val)?;
            }
            0x69 | 0x6B => {
                let m = self.modrm(bus, &i)?;
                let a = self.read_rm(bus, v, m.rm)?;
                let b = if op == 0x69 {
                    self.fetch_imm(bus, v)?
                } else {
                    self.fetch_simm8(bus)?
                };
                let (lo, _) = alu::mul(&mut self.eflags, v, a, b, true);
                self.set_reg(v, m.reg, lo);
            }
            0x6C..=0x6F | 0xA4..=0xA7 | 0xAA..=0xAF => self.string(bus, &i, op)?,
            0x70..=0x7F => {
                let rel = self.fetch_simm8(bus)?;
                if alu::condition(self.eflags, op & 0xF) {
                    self.jump_rel(&i, rel)?;
                }
            }
            0x80..=0x83 => {
                let size = i.bv(op);
                let m = self.modrm(bus, &i)?;
                let b = if op == 0x83 {
                    self.fetch_simm8(bus)?
                } else {
                    self.fetch_imm(bus, size)?
                };
                let a = if m.reg == 7 {
                    self.read_rm(bus, size, m.rm)?
                } else {
                    self.read_rm_w(bus, size, m.rm)?
                };
                let r = alu::group1(&mut self.eflags, m.reg, size, a, b);
                if m.reg != 7 {
                    self.write_rm(bus, size, m.rm, r)?;
                }
            }
            0x84 | 0x85 => {
                let size = i.bv(op);
                let m = self.modrm(bus, &i)?;
                let a = self.read_rm(bus, size, m.rm)?;
                let b = self.reg(size, m.reg);
                alu::logic(&mut self.eflags, size, a & b);
            }
            0x86 | 0x87 => {
                let size = i.bv(op);
                let m = self.modrm(bus, &i)?;
                let a = self.read_rm_w(bus, size, m.rm)?;
                let b = self.reg(size, m.reg);
                self.write_rm(bus, size, m.rm, b)?;
                self.set_reg(size, m.reg, a);
            }
            0x88 | 0x89 => {
                let size = i.bv(op);
                let m = self.modrm(bus, &i)?;
                let val = self.reg(size, m.reg);
                self.write_rm(bus, size, m.rm, val)?;
            }
            0x8A | 0x8B => {
                let size = i.bv(op);
                let m = self.modrm(bus, &i)?;
                let val = self.read_rm(bus, size, m.rm)?;
                self.set_reg(size, m.reg, val);
            }
            0x8C => {
                let m = self.modrm(bus, &i)?;
                if m.reg > 5 {
                    return Err(ud());
                }
                let sel = self.segs[m.reg as usize].selector.into();
                let size = if matches!(m.rm, Rm::Reg(_)) { v } else { 2 };
                self.write_rm(bus, size, m.rm, sel)?;
            }
            0x8D => {
                let m = self.modrm(bus, &i)?;
                let (_, off) = m.mem()?;
                self.set_reg(v, m.reg, off);
            }
            0x8E => {
                let m = self.modrm(bus, &i)?;
                let seg = m.reg as usize;
                if seg > 5 || seg == CS {
                    return Err(ud());
                }
                let sel = self.read_rm(bus, 2, m.rm)? as u16;
                self.load_seg(bus, seg, sel)?;
                if seg == SS {
                    self.inhibit_irq = true;
                    self.inhibit_tf = true;
                }
            }
            0x8F => {
                // The address of a memory destination uses the incremented ESP.
                let start = self.eip;
                let m = self.modrm(bus, &i)?;
                if m.reg != 0 {
                    return Err(ud());
                }
                let val = self.pop(bus, v)?;
                let dst = if matches!(m.rm, Rm::Mem(..)) {
                    self.eip = start;
                    self.modrm(bus, &i)?.rm
                } else {
                    m.rm
                };
                self.write_rm(bus, v, dst, val)?;
            }
            0x90..=0x97 => {
                let n = op & 7;
                let a = self.reg(v, 0);
                let b = self.reg(v, n);
                self.set_reg(v, 0, b);
                self.set_reg(v, n, a);
            }
            0x98 => {
                if i.op32 {
                    self.regs[EAX] = sext(self.regs[EAX], 2);
                } else {
                    let a = sext(self.regs[EAX], 1);
                    self.set_reg(2, 0, a);
                }
            }
            0x99 => {
                let sign = sext(self.reg(v, 0), v) as i32 >> 31;
                self.set_reg(v, 2, sign as u32);
            }
            0x9A | 0xEA => {
                let off = self.fetch_imm(bus, v)?;
                let sel = self.fetch16(bus)?;
                self.far_transfer(bus, sel, off, v, op == 0x9A)?;
            }
            0x9B => {
                if self.cr0 & (CR0_MP | CR0_TS) == CR0_MP | CR0_TS {
                    return Err(Fault::Exception(NM, None));
                }
            }
            0x9C => {
                self.check_v86_iopl()?;
                let f = self.eflags & !(VM | RF);
                self.push(bus, v, f)?;
            }
            0x9D => {
                self.check_v86_iopl()?;
                let f = self.pop(bus, v)?;
                let m = self.flags_mask();
                self.write_flags(f, m, v);
                self.eflags &= !RF;
            }
            0x9E => {
                let ah = self.reg(1, 4);
                self.write_flags(ah, SF | ZF | AF | PF | CF, 4);
            }
            0x9F => {
                let f = (self.eflags & 0xD5) | 2;
                self.set_reg(1, 4, f);
            }
            0xA0..=0xA3 => {
                let size = i.bv(op);
                let off = if i.addr32 {
                    self.fetch32(bus)?
                } else {
                    self.fetch16(bus)?.into()
                };
                let seg = i.seg.unwrap_or(DS);
                if op < 0xA2 {
                    let val = self.read_mem(bus, seg, off, size)?;
                    self.set_reg(size, 0, val);
                } else {
                    let val = self.reg(size, 0);
                    self.write_mem(bus, seg, off, size, val)?;
                }
            }
            0xA8 | 0xA9 => {
                let size = i.bv(op);
                let b = self.fetch_imm(bus, size)?;
                let a = self.reg(size, 0);
                alu::logic(&mut self.eflags, size, a & b);
            }
            0xB0..=0xB7 => {
                let val = self.fetch8(bus)?;
                self.set_reg(1, op & 7, val.into());
            }
            0xB8..=0xBF => {
                let val = self.fetch_imm(bus, v)?;
                self.set_reg(v, op & 7, val);
            }
            0xC0 | 0xC1 | 0xD0..=0xD3 => {
                let size = i.bv(op);
                let m = self.modrm(bus, &i)?;
                let count = match op {
                    0xC0 | 0xC1 => self.fetch8(bus)?.into(),
                    0xD0 | 0xD1 => 1,
                    _ => self.regs[ECX] & 0xFF,
                };
                let a = self.read_rm_w(bus, size, m.rm)?;
                let r = alu::shift(&mut self.eflags, m.reg, size, a, count);
                self.write_rm(bus, size, m.rm, r)?;
            }
            0xC2 | 0xC3 => {
                let release: u32 = if op == 0xC2 {
                    self.fetch16(bus)?.into()
                } else {
                    0
                };
                let target = self.pop(bus, v)?;
                let sp = self.regs[ESP].wrapping_add(release);
                self.set_sp(sp);
                self.jump(&i, target)?;
            }
            0xC4 | 0xC5 => {
                let seg = if op == 0xC4 { ES } else { DS };
                self.load_far_pointer(bus, &i, seg)?;
            }
            0xC6 | 0xC7 => {
                let size = i.bv(op);
                let m = self.modrm(bus, &i)?;
                if m.reg != 0 {
                    return Err(ud());
                }
                let val = self.fetch_imm(bus, size)?;
                self.write_rm(bus, size, m.rm, val)?;
            }
            0xC8 => self.enter(bus, &i)?,
            0xC9 => {
                let bp = self.regs[EBP];
                self.set_sp(bp);
                let val = self.pop(bus, v)?;
                self.set_reg(v, 5, val);
            }
            0xCA | 0xCB => {
                let release: u32 = if op == 0xCA {
                    self.fetch16(bus)?.into()
                } else {
                    0
                };
                self.far_return(bus, v, release)?;
            }
            0xCC => self.software_interrupt(bus, BP)?,
            0xCD => {
                let vector = self.fetch8(bus)?;
                self.check_v86_iopl()?;
                self.software_interrupt(bus, vector)?;
            }
            0xCE => {
                if self.eflags & OF != 0 {
                    self.software_interrupt(bus, OFLOW)?;
                }
            }
            0xCF => {
                self.check_v86_iopl()?;
                self.iret(bus, v)?;
            }
            0xD4 => {
                let base = u32::from(self.fetch8(bus)?);
                if base == 0 {
                    return Err(Fault::Exception(DE, None));
                }
                let al = self.reg(1, 0);
                let r = al % base;
                self.set_reg(2, 0, ((al / base) << 8) | r);
                alu::logic(&mut self.eflags, 1, r);
            }
            0xD5 => {
                let base = u32::from(self.fetch8(bus)?);
                let r = (self.reg(1, 0).wrapping_add(self.reg(1, 4) * base)) & 0xFF;
                self.set_reg(2, 0, r);
                alu::logic(&mut self.eflags, 1, r);
            }
            0xD6 => {
                let al = if self.eflags & CF != 0 { 0xFF } else { 0 };
                self.set_reg(1, 0, al);
            }
            0xD7 => {
                let off = self.regs[EBX].wrapping_add(self.reg(1, 0)) & i.addr_mask();
                let val = self.read_mem(bus, i.seg.unwrap_or(DS), off, 1)?;
                self.set_reg(1, 0, val);
            }
            0xD8..=0xDF => self.x87(bus, &i, op)?,
            0xE0..=0xE3 => {
                let rel = self.fetch_simm8(bus)?;
                let am = i.addr_mask();
                let mut count = self.regs[ECX] & am;
                let taken = if op == 0xE3 {
                    count == 0
                } else {
                    count = count.wrapping_sub(1) & am;
                    let z = self.eflags & ZF != 0;
                    count != 0 && (op == 0xE2 || (op == 0xE1) == z)
                };
                self.regs[ECX] = (self.regs[ECX] & !am) | count;
                if taken {
                    self.jump_rel(&i, rel)?;
                }
            }
            0xE4 | 0xE5 => {
                let port = self.fetch8(bus)?;
                self.port_in(bus, port.into(), i.bv(op))?;
            }
            0xE6 | 0xE7 => {
                let port = self.fetch8(bus)?;
                self.port_out(bus, port.into(), i.bv(op))?;
            }
            0xE8 => {
                let rel = self.fetch_imm(bus, v)?;
                let ret = self.eip;
                self.push(bus, v, ret)?;
                self.jump_rel(&i, rel)?;
            }
            0xE9 => {
                let rel = self.fetch_imm(bus, v)?;
                self.jump_rel(&i, rel)?;
            }
            0xEB => {
                let rel = self.fetch_simm8(bus)?;
                self.jump_rel(&i, rel)?;
            }
            0xEC | 0xED => self.port_in(bus, self.regs[EDX] as u16, i.bv(op))?,
            0xEE | 0xEF => self.port_out(bus, self.regs[EDX] as u16, i.bv(op))?,
            0xF1 => {
                // ICEBP: a debug exception without the software-interrupt privilege check.
                self.inhibit_tf = true;
                self.interrupt(bus, DB, None, Source::Hardware)?;
            }
            0xF4 => {
                self.require_cpl0()?;
                self.halted = true;
            }
            0xF5 => self.eflags ^= CF,
            0xF6 | 0xF7 => self.group3(bus, &i, op)?,
            0xF8 => self.eflags &= !CF,
            0xF9 => self.eflags |= CF,
            0xFA | 0xFB => {
                if self.pe() && u32::from(self.cpl) > (self.eflags & IOPL) >> 12 {
                    return Err(gp(0));
                }
                if op == 0xFA {
                    self.eflags &= !IF;
                } else {
                    if self.eflags & IF == 0 {
                        self.inhibit_irq = true;
                    }
                    self.eflags |= IF;
                }
            }
            0xFC => self.eflags &= !DF,
            0xFD => self.eflags |= DF,
            0xFE | 0xFF => self.group45(bus, &i, op)?,
            _ => return Err(ud()),
        }
        Ok(())
    }

    fn check_v86_iopl(&self) -> R<()> {
        if self.eflags & VM != 0 {
            return Err(Fault::Unimpl("virtual-8086 mode".into()));
        }
        Ok(())
    }

    /// LOCK is legal only on read-modify-write instructions with a memory destination.
    fn check_lock<B: Bus>(&mut self, bus: &mut B, i: &Insn, op: u8) -> R<()> {
        let start = self.eip;
        let ok = match op {
            0x00..=0x37 if op & 7 < 2 => self.modrm(bus, i)?.mem().is_ok(),
            0x80..=0x83 => {
                let m = self.modrm(bus, i)?;
                m.reg != 7 && m.mem().is_ok()
            }
            0x86 | 0x87 => self.modrm(bus, i)?.mem().is_ok(),
            0xF6 | 0xF7 => {
                let m = self.modrm(bus, i)?;
                matches!(m.reg, 2 | 3) && m.mem().is_ok()
            }
            0xFE | 0xFF => {
                let m = self.modrm(bus, i)?;
                m.reg < 2 && m.mem().is_ok()
            }
            _ => false,
        };
        self.eip = start;
        if ok { Ok(()) } else { Err(ud()) }
    }

    pub(crate) fn load_far_pointer<B: Bus>(&mut self, bus: &mut B, i: &Insn, seg: usize) -> R<()> {
        let m = self.modrm(bus, i)?;
        let (s, off) = m.mem()?;
        let v = i.v();
        let val = self.read_mem(bus, s, off, v)?;
        let sel = self.read_mem(bus, s, off.wrapping_add(v.into()) & i.addr_mask(), 2)? as u16;
        self.load_seg(bus, seg, sel)?;
        self.set_reg(v, m.reg, val);
        if seg == SS {
            self.inhibit_irq = true;
            self.inhibit_tf = true;
        }
        Ok(())
    }

    fn enter<B: Bus>(&mut self, bus: &mut B, i: &Insn) -> R<()> {
        let v = i.v();
        let alloc = u32::from(self.fetch16(bus)?);
        let level = self.fetch8(bus)? & 31;
        let bp = self.reg(v, 5);
        self.push(bus, v, bp)?;
        let frame = self.regs[ESP];
        if level > 0 {
            let m = self.sp_mask();
            let mut ptr = self.regs[EBP] & m;
            for _ in 1..level {
                ptr = ptr.wrapping_sub(v.into()) & m;
                let val = self.read_mem(bus, SS, ptr, v)?;
                self.push(bus, v, val)?;
            }
            let f = frame & alu::mask(v);
            self.push(bus, v, f)?;
        }
        self.set_reg(v, 5, frame);
        let sp = self.regs[ESP].wrapping_sub(alloc);
        self.set_sp(sp);
        Ok(())
    }

    fn group3<B: Bus>(&mut self, bus: &mut B, i: &Insn, op: u8) -> R<()> {
        let size = i.bv(op);
        let m = self.modrm(bus, i)?;
        match m.reg {
            0 | 1 => {
                let a = self.read_rm(bus, size, m.rm)?;
                let b = self.fetch_imm(bus, size)?;
                alu::logic(&mut self.eflags, size, a & b);
            }
            2 => {
                let a = self.read_rm_w(bus, size, m.rm)?;
                self.write_rm(bus, size, m.rm, !a & mask(size))?;
            }
            3 => {
                let a = self.read_rm_w(bus, size, m.rm)?;
                let r = alu::sub(&mut self.eflags, size, 0, a, 0);
                self.write_rm(bus, size, m.rm, r)?;
            }
            4 | 5 => {
                let b = self.read_rm(bus, size, m.rm)?;
                let a = self.reg(size, 0);
                let (lo, hi) = alu::mul(&mut self.eflags, size, a, b, m.reg == 5);
                if size == 1 {
                    self.set_reg(2, 0, lo | (hi << 8));
                } else {
                    self.set_reg(size, 0, lo);
                    self.set_reg(size, 2, hi);
                }
            }
            _ => {
                let d = self.read_rm(bus, size, m.rm)?;
                let (hi, lo) = if size == 1 {
                    (self.reg(1, 4), self.reg(1, 0))
                } else {
                    (self.reg(size, 2), self.reg(size, 0))
                };
                let Some((q, r)) = alu::div(size, hi, lo, d, m.reg == 7) else {
                    return Err(Fault::Exception(DE, None));
                };
                if size == 1 {
                    self.set_reg(2, 0, q | (r << 8));
                } else {
                    self.set_reg(size, 0, q);
                    self.set_reg(size, 2, r);
                }
            }
        }
        Ok(())
    }

    /// FE and FF.
    fn group45<B: Bus>(&mut self, bus: &mut B, i: &Insn, op: u8) -> R<()> {
        let size = i.bv(op);
        let v = i.v();
        let m = self.modrm(bus, i)?;
        match m.reg {
            0 | 1 => {
                let a = self.read_rm_w(bus, size, m.rm)?;
                let r = alu::incdec(&mut self.eflags, size, a, m.reg == 1);
                self.write_rm(bus, size, m.rm, r)?;
            }
            _ if op == 0xFE => return Err(ud()),
            2 => {
                let target = self.read_rm(bus, v, m.rm)?;
                let ret = self.eip;
                self.push(bus, v, ret)?;
                self.jump(i, target)?;
            }
            4 => {
                let target = self.read_rm(bus, v, m.rm)?;
                self.jump(i, target)?;
            }
            3 | 5 => {
                let (s, off) = m.mem()?;
                let target = self.read_mem(bus, s, off, v)?;
                let sel =
                    self.read_mem(bus, s, off.wrapping_add(v.into()) & i.addr_mask(), 2)? as u16;
                self.far_transfer(bus, sel, target, v, m.reg == 3)?;
            }
            6 => {
                let val = self.read_rm(bus, v, m.rm)?;
                self.push(bus, v, val)?;
            }
            _ => return Err(ud()),
        }
        Ok(())
    }

    fn daa_das(&mut self, subtract: bool) {
        let al = self.reg(1, 0);
        let old_cf = self.eflags & CF != 0;
        let mut r = al;
        let mut cf = false;
        let mut af = false;
        if al & 0xF > 9 || self.eflags & AF != 0 {
            r = if subtract { r.wrapping_sub(6) } else { r + 6 };
            cf = old_cf || if subtract { al < 6 } else { al + 6 > 0xFF };
            af = true;
        }
        if al > 0x99 || old_cf {
            r = if subtract {
                r.wrapping_sub(0x60)
            } else {
                r + 0x60
            };
            cf = true;
        }
        r &= 0xFF;
        self.set_reg(1, 0, r);
        self.eflags &= !(CF | AF | OF);
        if cf {
            self.eflags |= CF;
        }
        if af {
            self.eflags |= AF;
        }
        alu::szp(&mut self.eflags, 1, r);
    }

    fn aaa_aas(&mut self, subtract: bool) {
        let mut ax = self.reg(2, 0);
        if ax & 0xF > 9 || self.eflags & AF != 0 {
            ax = if subtract {
                ax.wrapping_sub(0x106)
            } else {
                ax.wrapping_add(0x106)
            };
            self.eflags |= AF | CF;
        } else {
            self.eflags &= !(AF | CF);
        }
        self.set_reg(2, 0, ax & 0xFF0F);
        alu::szp(&mut self.eflags, 1, ax & 0x0F);
    }
}
