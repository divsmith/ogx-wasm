//! Segmentation checks, paging, the software TLB and memory accessors.

use crate::*;

const TLB_SIZE: usize = 1024;
const VALID: u32 = 1;
const USER: u8 = 1;
const WRITABLE: u8 = 2;
const DIRTY: u8 = 4;

#[derive(Clone, Copy, Default)]
struct Entry {
    /// Linear page address | VALID.
    tag: u32,
    phys: u32,
    flags: u8,
}

/// Software TLB, direct mapped on the linear page number.
pub struct Tlb {
    entries: Box<[Entry; TLB_SIZE]>,
}

impl Default for Tlb {
    fn default() -> Self {
        Tlb {
            entries: Box::new([Entry::default(); TLB_SIZE]),
        }
    }
}

impl Tlb {
    pub fn flush(&mut self) {
        self.entries.fill(Entry::default());
    }
    pub fn flush_page(&mut self, linear: u32) {
        // A 4 MB page is cached as individual 4 KB entries; drop them all.
        let region = linear & 0xFFC0_0000;
        let page = linear & 0xFFFF_F000;
        for e in self.entries.iter_mut() {
            if e.tag & 0xFFFF_F000 == page || e.tag & 0xFFC0_0000 == region {
                *e = Entry::default();
            }
        }
    }
}

struct Walk {
    /// Physical page of the accessed 4 KB page.
    phys: u32,
    user: bool,
    writable: bool,
    /// Address and value of the page directory entry and, for 4 KB pages, table entry.
    pde: (u32, u32),
    pte: Option<(u32, u32)>,
}

impl Cpu {
    /// Walk the page tables without side effects. `Err` holds the P bit of the error code.
    fn walk<B: Bus>(&self, bus: &mut B, linear: u32) -> Result<Walk, u32> {
        let pde_addr = (self.cr3 & 0xFFFF_F000) + (linear >> 22) * 4;
        let pde = bus.mem_read(pde_addr, 4);
        if pde & 1 == 0 {
            return Err(0);
        }
        if pde & 0x80 != 0 && self.cr4 & CR4_PSE != 0 {
            return Ok(Walk {
                phys: (pde & 0xFFC0_0000) | (linear & 0x003F_F000),
                user: pde & 4 != 0,
                writable: pde & 2 != 0,
                pde: (pde_addr, pde),
                pte: None,
            });
        }
        let pte_addr = (pde & 0xFFFF_F000) + ((linear >> 12) & 0x3FF) * 4;
        let pte = bus.mem_read(pte_addr, 4);
        if pte & 1 == 0 {
            return Err(0);
        }
        Ok(Walk {
            phys: pte & 0xFFFF_F000,
            user: pde & pte & 4 != 0,
            writable: pde & pte & 2 != 0,
            pde: (pde_addr, pde),
            pte: Some((pte_addr, pte)),
        })
    }

    /// Translate a linear address for an access, setting A/D bits or raising #PF.
    #[inline]
    pub(crate) fn translate<B: Bus>(
        &mut self,
        bus: &mut B,
        linear: u32,
        write: bool,
        user: bool,
    ) -> R<u32> {
        if self.cr0 & CR0_PG == 0 {
            return Ok(linear);
        }
        let page = linear & 0xFFFF_F000;
        let index = ((linear >> 12) as usize) & (TLB_SIZE - 1);
        let e = self.tlb.entries[index];
        if e.tag == (page | VALID) {
            let allowed = (!user || e.flags & USER != 0)
                && (!write || (e.flags & WRITABLE != 0 || (!user && self.cr0 & CR0_WP == 0)));
            if allowed && (!write || e.flags & DIRTY != 0) {
                return Ok(e.phys | (linear & 0xFFF));
            }
        }
        self.translate_slow(bus, linear, write, user)
    }

    /// Miss, first write, or a permission failure: walk the tables again.
    #[cold]
    #[inline(never)]
    fn translate_slow<B: Bus>(
        &mut self,
        bus: &mut B,
        linear: u32,
        write: bool,
        user: bool,
    ) -> R<u32> {
        let page = linear & 0xFFFF_F000;
        let index = ((linear >> 12) as usize) & (TLB_SIZE - 1);
        let error = (u32::from(write) << 1) | (u32::from(user) << 2);
        let walk = match self.walk(bus, linear) {
            Ok(w) => w,
            Err(p) => return Err(self.page_fault(linear, error | p)),
        };
        if (user && !walk.user) || (write && !walk.writable && (user || self.cr0 & CR0_WP != 0)) {
            return Err(self.page_fault(linear, error | 1));
        }
        let dirty_bit = if write { 0x40 } else { 0 };
        let (pde_addr, pde) = walk.pde;
        match walk.pte {
            Some((pte_addr, pte)) => {
                if pde & 0x20 == 0 {
                    bus.mem_write(pde_addr, 4, pde | 0x20);
                }
                if pte | 0x20 | dirty_bit != pte {
                    bus.mem_write(pte_addr, 4, pte | 0x20 | dirty_bit);
                }
            }
            None => {
                if pde | 0x20 | dirty_bit != pde {
                    bus.mem_write(pde_addr, 4, pde | 0x20 | dirty_bit);
                }
            }
        }
        let was_dirty = walk.pte.map_or(pde, |p| p.1) & 0x40 != 0;
        let mut f = 0;
        if walk.user {
            f |= USER;
        }
        if walk.writable {
            f |= WRITABLE;
        }
        if write || was_dirty {
            f |= DIRTY;
        }
        self.tlb.entries[index] = Entry {
            tag: page | VALID,
            phys: walk.phys,
            flags: f,
        };
        Ok(walk.phys | (linear & 0xFFF))
    }

    fn page_fault(&mut self, linear: u32, code: u32) -> Fault {
        self.cr2 = linear;
        Fault::Exception(PFAULT, Some(code))
    }

    /// Translate without setting A/D bits or faulting.
    pub fn translate_debug<B: Bus>(&self, bus: &mut B, linear: u32) -> Option<u32> {
        if self.cr0 & CR0_PG == 0 {
            return Some(linear);
        }
        self.walk(bus, linear)
            .ok()
            .map(|w| w.phys | (linear & 0xFFF))
    }

    /// Read 1, 2 or 4 bytes at a linear address. `write` requests write permission
    /// (for read-modify-write instructions).
    pub(crate) fn read_lin<B: Bus>(
        &mut self,
        bus: &mut B,
        lin: u32,
        size: u8,
        user: bool,
        write: bool,
    ) -> R<u32> {
        if (lin & 0xFFF) + u32::from(size) <= 0x1000 {
            let pa = self.translate(bus, lin, write, user)?;
            return Ok(bus.mem_read(pa, size));
        }
        let mut pa = [0; 4];
        for i in 0..size {
            pa[i as usize] = self.translate(bus, lin.wrapping_add(i.into()), write, user)?;
        }
        let mut v = 0;
        for (i, &p) in pa.iter().take(size.into()).enumerate() {
            v |= (bus.mem_read(p, 1) & 0xFF) << (8 * i);
        }
        Ok(v)
    }

    /// Write 1, 2 or 4 bytes. Both pages of a split access are checked before writing.
    pub(crate) fn write_lin<B: Bus>(
        &mut self,
        bus: &mut B,
        lin: u32,
        size: u8,
        v: u32,
        user: bool,
    ) -> R<()> {
        if (lin & 0xFFF) + u32::from(size) <= 0x1000 {
            let pa = self.translate(bus, lin, true, user)?;
            bus.mem_write(pa, size, v);
            return Ok(());
        }
        let mut pa = [0; 4];
        for i in 0..size {
            pa[i as usize] = self.translate(bus, lin.wrapping_add(i.into()), true, user)?;
        }
        for (i, &p) in pa.iter().take(size.into()).enumerate() {
            bus.mem_write(p, 1, (v >> (8 * i)) & 0xFF);
        }
        Ok(())
    }

    /// Apply segment type and limit checks and return the linear address.
    pub(crate) fn linear(&self, seg: usize, off: u32, size: u32, write: bool) -> R<u32> {
        let s = &self.segs[seg];
        // Present, writable, expand-up data that covers everything: the usual case.
        if s.attr & 0x9E == 0x92 && s.limit == 0xFFFF_FFFF {
            return Ok(s.base.wrapping_add(off));
        }
        let fail = || Fault::Exception(if seg == SS { SSF } else { GP }, Some(0));
        let code = s.attr & 0x18 == 0x18;
        if self.pe() {
            if !s.present() {
                return Err(fail());
            }
            let readable_or_writable = s.attr & 2 != 0;
            if (code && write) || ((code || write) && !readable_or_writable) {
                return Err(fail());
            }
        }
        let end = u64::from(off) + u64::from(size) - 1;
        if !code && s.attr & 4 != 0 {
            // Expand-down.
            let top: u64 = if s.big() { 0xFFFF_FFFF } else { 0xFFFF };
            if off <= s.limit || end > top {
                return Err(fail());
            }
        } else if end > u64::from(s.limit) && s.limit != 0xFFFF_FFFF {
            return Err(fail());
        }
        Ok(s.base.wrapping_add(off))
    }

    pub(crate) fn read_mem<B: Bus>(
        &mut self,
        bus: &mut B,
        seg: usize,
        off: u32,
        size: u8,
    ) -> R<u32> {
        let lin = self.linear(seg, off, size.into(), false)?;
        self.read_lin(bus, lin, size, self.cpl == 3, false)
    }

    /// Read with write intent, for read-modify-write instructions.
    pub(crate) fn read_mem_w<B: Bus>(
        &mut self,
        bus: &mut B,
        seg: usize,
        off: u32,
        size: u8,
    ) -> R<u32> {
        let lin = self.linear(seg, off, size.into(), true)?;
        self.read_lin(bus, lin, size, self.cpl == 3, true)
    }

    pub(crate) fn write_mem<B: Bus>(
        &mut self,
        bus: &mut B,
        seg: usize,
        off: u32,
        size: u8,
        v: u32,
    ) -> R<()> {
        let lin = self.linear(seg, off, size.into(), true)?;
        self.write_lin(bus, lin, size, v, self.cpl == 3)
    }

    /// Verify that `size` bytes at seg:off can be written, without writing.
    pub(crate) fn probe_write<B: Bus>(
        &mut self,
        bus: &mut B,
        seg: usize,
        off: u32,
        size: u8,
    ) -> R<()> {
        let lin = self.linear(seg, off, size.into(), true)?;
        let user = self.cpl == 3;
        self.translate(bus, lin, true, user)?;
        self.translate(bus, lin.wrapping_add(u32::from(size) - 1), true, user)?;
        Ok(())
    }

    /// Supervisor access for descriptor tables and the TSS.
    pub(crate) fn read_sys<B: Bus>(&mut self, bus: &mut B, lin: u32, size: u8) -> R<u32> {
        self.read_lin(bus, lin, size, false, false)
    }
    pub(crate) fn write_sys<B: Bus>(&mut self, bus: &mut B, lin: u32, size: u8, v: u32) -> R<()> {
        self.write_lin(bus, lin, size, v, false)
    }

    pub(crate) fn sp_mask(&self) -> u32 {
        if self.segs[SS].big() {
            0xFFFF_FFFF
        } else {
            0xFFFF
        }
    }

    pub(crate) fn set_sp(&mut self, sp: u32) {
        let m = self.sp_mask();
        self.regs[ESP] = (self.regs[ESP] & !m) | (sp & m);
    }

    pub(crate) fn push<B: Bus>(&mut self, bus: &mut B, size: u8, v: u32) -> R<()> {
        let sp = self.regs[ESP].wrapping_sub(size.into()) & self.sp_mask();
        self.write_mem(bus, SS, sp, size, v)?;
        self.set_sp(sp);
        Ok(())
    }

    pub(crate) fn pop<B: Bus>(&mut self, bus: &mut B, size: u8) -> R<u32> {
        let sp = self.regs[ESP] & self.sp_mask();
        let v = self.read_mem(bus, SS, sp, size)?;
        self.set_sp(sp.wrapping_add(size.into()));
        Ok(v)
    }
}
