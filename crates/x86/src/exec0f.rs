//! The two-byte (0F) opcode map.

use crate::alu::{self, mask, sext};
use crate::exec::{Insn, Rm};
use crate::flags::*;
use crate::*;

impl Cpu {
    pub(crate) fn exec_0f<B: Bus>(&mut self, bus: &mut B, i: Insn) -> R<()> {
        let op = self.fetch8(bus)?;
        let v = i.v();
        if i.lock {
            let start = self.eip;
            let ok = match op {
                0xAB | 0xB0 | 0xB1 | 0xB3 | 0xBB | 0xC0 | 0xC1 => {
                    self.modrm(bus, &i)?.mem().is_ok()
                }
                0xBA => {
                    let m = self.modrm(bus, &i)?;
                    m.reg > 4 && m.mem().is_ok()
                }
                0xC7 => {
                    let m = self.modrm(bus, &i)?;
                    m.reg == 1 && m.mem().is_ok()
                }
                0x20 | 0x22 => return Err(ud()),
                _ => false,
            };
            self.eip = start;
            if !ok {
                return Err(ud());
            }
        }
        match op {
            0x00 => self.group6(bus, &i)?,
            0x01 => self.group7(bus, &i)?,
            0x02 | 0x03 => {
                if !self.pe() {
                    return Err(ud());
                }
                let m = self.modrm(bus, &i)?;
                let sel = self.read_rm(bus, 2, m.rm)? as u16;
                match self.lar_lsl(bus, sel, op == 3)? {
                    Some(val) => {
                        self.set_reg(v, m.reg, val);
                        self.eflags |= ZF;
                    }
                    None => self.eflags &= !ZF,
                }
            }
            0x06 => {
                self.require_cpl0()?;
                self.cr0 &= !CR0_TS;
            }
            0x08 | 0x09 => self.require_cpl0()?, // INVD, WBINVD
            0x0B | 0xB9 | 0xFF => return Err(ud()),
            0x18..=0x1F => {
                // Prefetch hints and multi-byte NOPs.
                self.modrm(bus, &i)?;
            }
            0x20..=0x23 => self.mov_control(bus, op)?,
            0x30 => {
                self.require_cpl0()?;
                self.wrmsr(bus)?;
            }
            0x31 => {
                if self.cr4 & CR4_TSD != 0 {
                    self.require_cpl0()?;
                }
                let t = bus.tsc();
                self.regs[EAX] = t as u32;
                self.regs[EDX] = (t >> 32) as u32;
            }
            0x32 => {
                self.require_cpl0()?;
                self.rdmsr(bus)?;
            }
            0x33 => return Err(Fault::Unimpl("RDPMC".into())),
            0x34 => self.sysenter()?,
            0x35 => self.sysexit()?,
            0x40..=0x4F => {
                let m = self.modrm(bus, &i)?;
                let val = self.read_rm(bus, v, m.rm)?;
                if alu::condition(self.eflags, op & 0xF) {
                    self.set_reg(v, m.reg, val);
                }
            }
            0x80..=0x8F => {
                let rel = self.fetch_imm(bus, v)?;
                if alu::condition(self.eflags, op & 0xF) {
                    self.jump_rel(&i, rel)?;
                }
            }
            0x90..=0x9F => {
                let m = self.modrm(bus, &i)?;
                let val = alu::condition(self.eflags, op & 0xF).into();
                self.write_rm(bus, 1, m.rm, val)?;
            }
            0xA0 | 0xA8 => {
                let seg = if op == 0xA0 { FS } else { GS };
                let sel = self.segs[seg].selector.into();
                self.push(bus, v, sel)?;
            }
            0xA1 | 0xA9 => {
                let seg = if op == 0xA1 { FS } else { GS };
                let sel = self.pop(bus, v)? as u16;
                self.load_seg(bus, seg, sel)?;
            }
            0xA2 => self.cpuid(),
            0xA3 | 0xAB | 0xB3 | 0xBB => {
                let kind = (op >> 3) & 3; // BT BTS BTR BTC
                self.bit_test(bus, &i, kind, None)?;
            }
            0xBA => {
                let start = self.eip;
                let reg = self.modrm(bus, &i)?.reg;
                self.eip = start;
                if reg < 4 {
                    return Err(ud());
                }
                self.bit_test(bus, &i, reg - 4, Some(()))?;
            }
            0xA4 | 0xA5 | 0xAC | 0xAD => {
                let m = self.modrm(bus, &i)?;
                let count = if op & 1 == 0 {
                    self.fetch8(bus)?.into()
                } else {
                    self.regs[ECX] & 0xFF
                };
                let dst = self.read_rm_w(bus, v, m.rm)?;
                let src = self.reg(v, m.reg);
                let r = alu::double_shift(&mut self.eflags, v, dst, src, count, op >= 0xAC);
                self.write_rm(bus, v, m.rm, r)?;
            }
            0xAE => self.group15(bus, &i)?,
            0xAF => {
                let m = self.modrm(bus, &i)?;
                let b = self.read_rm(bus, v, m.rm)?;
                let a = self.reg(v, m.reg);
                let (lo, _) = alu::mul(&mut self.eflags, v, a, b, true);
                self.set_reg(v, m.reg, lo);
            }
            0xB0 | 0xB1 => {
                let size = i.bv(op);
                let m = self.modrm(bus, &i)?;
                let dst = self.read_rm_w(bus, size, m.rm)?;
                let acc = self.reg(size, 0);
                alu::sub(&mut self.eflags, size, acc, dst, 0);
                if self.eflags & ZF != 0 {
                    let src = self.reg(size, m.reg);
                    self.write_rm(bus, size, m.rm, src)?;
                } else {
                    // The destination is written back unchanged.
                    self.write_rm(bus, size, m.rm, dst)?;
                    self.set_reg(size, 0, dst);
                }
            }
            0xB2 => self.load_far_pointer(bus, &i, SS)?,
            0xB4 => self.load_far_pointer(bus, &i, FS)?,
            0xB5 => self.load_far_pointer(bus, &i, GS)?,
            0xB6 | 0xB7 | 0xBE | 0xBF => {
                let size = if op & 1 == 0 { 1 } else { 2 };
                let m = self.modrm(bus, &i)?;
                let mut val = self.read_rm(bus, size, m.rm)?;
                if op >= 0xBE {
                    val = sext(val, size);
                }
                self.set_reg(v, m.reg, val);
            }
            0xBC | 0xBD => {
                let m = self.modrm(bus, &i)?;
                let val = self.read_rm(bus, v, m.rm)? & mask(v);
                if val == 0 {
                    self.eflags |= ZF;
                } else {
                    let index = if op == 0xBC {
                        val.trailing_zeros()
                    } else {
                        31 - val.leading_zeros()
                    };
                    self.set_reg(v, m.reg, index);
                    self.eflags &= !ZF;
                }
            }
            0xC0 | 0xC1 => {
                let size = i.bv(op);
                let m = self.modrm(bus, &i)?;
                let dst = self.read_rm_w(bus, size, m.rm)?;
                let src = self.reg(size, m.reg);
                let mut f = self.eflags;
                let sum = alu::add(&mut f, size, dst, src, 0);
                // Source first, so that XADD r, r ends with the sum.
                if let Rm::Mem(..) = m.rm {
                    self.write_rm(bus, size, m.rm, sum)?;
                    self.set_reg(size, m.reg, dst);
                } else {
                    self.set_reg(size, m.reg, dst);
                    self.write_rm(bus, size, m.rm, sum)?;
                }
                self.eflags = f;
            }
            0xC7 => {
                let m = self.modrm(bus, &i)?;
                if m.reg != 1 {
                    return Err(ud());
                }
                let (s, off) = m.mem()?;
                let high = off.wrapping_add(4) & i.addr_mask();
                let lo = self.read_mem_w(bus, s, off, 4)?;
                let hi = self.read_mem_w(bus, s, high, 4)?;
                if lo == self.regs[EAX] && hi == self.regs[EDX] {
                    self.write_mem(bus, s, off, 4, self.regs[EBX])?;
                    self.write_mem(bus, s, high, 4, self.regs[ECX])?;
                    self.eflags |= ZF;
                } else {
                    self.write_mem(bus, s, off, 4, lo)?;
                    self.write_mem(bus, s, high, 4, hi)?;
                    self.regs[EAX] = lo;
                    self.regs[EDX] = hi;
                    self.eflags &= !ZF;
                }
            }
            0xC8..=0xCF => {
                // BSWAP with a 16-bit operand is undefined; hardware clears the register.
                let n = (op & 7) as usize;
                if i.op32 {
                    self.regs[n] = self.regs[n].swap_bytes();
                } else {
                    self.regs[n] &= 0xFFFF_0000;
                }
            }
            // MMX and SSE.
            0x10..=0x17 | 0x28..=0x2F | 0x50..=0x7F | 0xC2..=0xC6 | 0xD0..=0xFE => {
                let prefix = match i.rep {
                    0 if i.op32 == self.segs[CS].big() => "",
                    0 => "66 ",
                    0xF2 => "f2 ",
                    _ => "f3 ",
                };
                return Err(Fault::Unimpl(format!("MMX/SSE opcode {prefix}0f {op:02x}")));
            }
            _ => return Err(ud()),
        }
        Ok(())
    }

    /// BT BTS BTR BTC with a register or immediate bit offset.
    fn bit_test<B: Bus>(&mut self, bus: &mut B, i: &Insn, kind: u8, imm: Option<()>) -> R<()> {
        let v = i.v();
        let bits = u32::from(v) * 8;
        let m = self.modrm(bus, i)?;
        let offset = match imm {
            Some(()) => u32::from(self.fetch8(bus)?) % bits,
            None => self.reg(v, m.reg),
        };
        let rm = match m.rm {
            Rm::Mem(s, o) if imm.is_none() => {
                // A register offset addresses the whole bit string around the operand.
                let words = (sext(offset, v) as i32) >> bits.trailing_zeros();
                let delta = (words as u32).wrapping_mul(v.into());
                Rm::Mem(s, o.wrapping_add(delta) & i.addr_mask())
            }
            other => other,
        };
        let bit = 1u32 << (offset % bits);
        let val = if kind == 0 {
            self.read_rm(bus, v, rm)?
        } else {
            self.read_rm_w(bus, v, rm)?
        };
        match kind {
            1 => self.write_rm(bus, v, rm, val | bit)?,
            2 => self.write_rm(bus, v, rm, val & !bit)?,
            3 => self.write_rm(bus, v, rm, val ^ bit)?,
            _ => {}
        }
        if val & bit != 0 {
            self.eflags |= CF;
        } else {
            self.eflags &= !CF;
        }
        Ok(())
    }

    /// SLDT STR LLDT LTR VERR VERW.
    fn group6<B: Bus>(&mut self, bus: &mut B, i: &Insn) -> R<()> {
        if !self.pe() {
            return Err(ud());
        }
        let m = self.modrm(bus, i)?;
        match m.reg {
            0 | 1 => {
                let sel = if m.reg == 0 {
                    self.ldtr.selector
                } else {
                    self.tr.selector
                };
                let size = if matches!(m.rm, Rm::Reg(_)) { i.v() } else { 2 };
                self.write_rm(bus, size, m.rm, sel.into())?;
            }
            2 | 3 => {
                self.require_cpl0()?;
                let sel = self.read_rm(bus, 2, m.rm)? as u16;
                if m.reg == 2 {
                    self.lldt(bus, sel)?;
                } else {
                    self.ltr(bus, sel)?;
                }
            }
            4 | 5 => {
                let sel = self.read_rm(bus, 2, m.rm)? as u16;
                if self.verify(bus, sel, m.reg == 5)? {
                    self.eflags |= ZF;
                } else {
                    self.eflags &= !ZF;
                }
            }
            _ => return Err(ud()),
        }
        Ok(())
    }

    /// SGDT SIDT LGDT LIDT SMSW LMSW INVLPG.
    fn group7<B: Bus>(&mut self, bus: &mut B, i: &Insn) -> R<()> {
        let m = self.modrm(bus, i)?;
        match m.reg {
            0 | 1 => {
                let t = if m.reg == 0 { self.gdtr } else { self.idtr };
                let (s, off) = m.mem()?;
                let base_off = off.wrapping_add(2) & i.addr_mask();
                self.probe_write(bus, s, base_off, 4)?;
                self.write_mem(bus, s, off, 2, t.limit)?;
                self.write_mem(bus, s, base_off, 4, t.base)?;
            }
            2 | 3 => {
                self.require_cpl0()?;
                let (s, off) = m.mem()?;
                let limit = self.read_mem(bus, s, off, 2)?;
                let mut base = self.read_mem(bus, s, off.wrapping_add(2) & i.addr_mask(), 4)?;
                if !i.op32 {
                    base &= 0x00FF_FFFF;
                }
                let t = DescTable { base, limit };
                if m.reg == 2 {
                    self.gdtr = t;
                } else {
                    self.idtr = t;
                }
            }
            4 => {
                let size = if matches!(m.rm, Rm::Reg(_)) { i.v() } else { 2 };
                self.write_rm(bus, size, m.rm, self.cr0)?;
            }
            6 => {
                self.require_cpl0()?;
                let val = self.read_rm(bus, 2, m.rm)?;
                // LMSW sets PE, MP, EM, TS; it cannot clear PE.
                let cr0 = (self.cr0 & !0xE) | (val & 0xF);
                self.write_cr0(cr0)?;
            }
            7 => {
                self.require_cpl0()?;
                let (s, off) = m.mem()?;
                let lin = self.segs[s].base.wrapping_add(off);
                self.tlb.flush_page(lin);
            }
            _ => return Err(ud()),
        }
        Ok(())
    }

    fn write_cr0(&mut self, value: u32) -> R<()> {
        let value = (value & 0xE005_003F) | 0x10;
        if value & CR0_PG != 0 && value & CR0_PE == 0 {
            return Err(gp(0));
        }
        // NW without CD is invalid.
        if value & (1 << 29) != 0 && value & (1 << 30) == 0 {
            return Err(gp(0));
        }
        if value & CR0_PG != 0 && self.cr4 & CR4_PAE != 0 {
            return Err(Fault::Unimpl("PAE paging".into()));
        }
        if value & CR0_PE == 0 {
            self.cpl = 0;
        }
        self.cr0 = value;
        self.tlb.flush();
        Ok(())
    }

    fn mov_control<B: Bus>(&mut self, bus: &mut B, op: u8) -> R<()> {
        let byte = self.fetch8(bus)?;
        let cr = (byte >> 3) & 7;
        let r = (byte & 7) as usize;
        self.require_cpl0()?;
        match op {
            0x20 => {
                self.regs[r] = match cr {
                    0 => self.cr0,
                    2 => self.cr2,
                    3 => self.cr3,
                    4 => self.cr4,
                    _ => return Err(ud()),
                }
            }
            0x22 => {
                let val = self.regs[r];
                match cr {
                    0 => self.write_cr0(val)?,
                    2 => self.cr2 = val,
                    3 => {
                        self.cr3 = val;
                        self.tlb.flush();
                    }
                    4 => {
                        // VME PVI TSD DE PSE PAE MCE PGE PCE OSFXSR OSXMMEXCPT
                        if val & !0x7FF != 0 {
                            return Err(gp(0));
                        }
                        if val & CR4_PAE != 0 && self.cr0 & CR0_PG != 0 {
                            return Err(Fault::Unimpl("PAE paging".into()));
                        }
                        self.cr4 = val;
                        self.tlb.flush();
                    }
                    _ => return Err(ud()),
                }
            }
            _ => {
                let mut n = cr as usize;
                if n == 4 || n == 5 {
                    if self.cr4 & CR4_DE != 0 {
                        return Err(ud());
                    }
                    n += 2;
                }
                if op == 0x21 {
                    self.regs[r] = self.dr[n];
                } else {
                    let val = self.regs[r];
                    if n == 7 && val & 0xFF != 0 {
                        return Err(Fault::Unimpl(
                            "hardware breakpoints (DR7 enable bits)".into(),
                        ));
                    }
                    self.dr[n] = val;
                }
            }
        }
        Ok(())
    }

    /// FXSAVE FXRSTOR LDMXCSR STMXCSR, fences and CLFLUSH.
    fn group15<B: Bus>(&mut self, bus: &mut B, i: &Insn) -> R<()> {
        let m = self.modrm(bus, i)?;
        let Rm::Mem(s, off) = m.rm else {
            return if m.reg >= 5 { Ok(()) } else { Err(ud()) };
        };
        match m.reg {
            2 | 3 => {
                if self.cr0 & CR0_EM != 0 || self.cr4 & CR4_OSFXSR == 0 {
                    return Err(ud());
                }
                if self.cr0 & CR0_TS != 0 {
                    return Err(Fault::Exception(NM, None));
                }
                if m.reg == 2 {
                    let val = self.read_mem(bus, s, off, 4)?;
                    if val & !0xFFBF != 0 {
                        return Err(gp(0));
                    }
                    self.mxcsr = val;
                } else {
                    self.write_mem(bus, s, off, 4, self.mxcsr)?;
                }
                Ok(())
            }
            0 | 1 => Err(Fault::Unimpl(format!(
                "{} (0f ae /{})",
                ["FXSAVE", "FXRSTOR"][m.reg as usize],
                m.reg
            ))),
            7 => Ok(()), // CLFLUSH
            _ => Err(ud()),
        }
    }
}
