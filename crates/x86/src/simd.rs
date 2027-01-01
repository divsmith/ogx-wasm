//! MMX and SSE1. Reciprocal approximations return exact results, as QEMU does;
//! MXCSR rounding applies to integer conversions only, and its exception flags
//! are not set.

use crate::exec::{Insn, Rm};
use crate::f80::F80;
use crate::flags::{AF, CF, OF, PF, SF, ZF};
use crate::*;

type Xmm = [u32; 4];

fn bytes(a: u64, b: u64, f: impl Fn(u8, u8) -> u8) -> u64 {
    let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
    u64::from_le_bytes(std::array::from_fn(|i| f(a[i], b[i])))
}

fn words(a: u64, b: u64, f: impl Fn(u16, u16) -> u16) -> u64 {
    (0..4).fold(0, |r, i| {
        r | u64::from(f((a >> (16 * i)) as u16, (b >> (16 * i)) as u16)) << (16 * i)
    })
}

fn dwords(a: u64, b: u64, f: impl Fn(u32, u32) -> u32) -> u64 {
    u64::from(f(a as u32, b as u32)) | u64::from(f((a >> 32) as u32, (b >> 32) as u32)) << 32
}

fn all<T: From<u8> + std::ops::Not<Output = T>>(c: bool) -> T {
    if c { !T::from(0) } else { T::from(0) }
}

fn word(v: u64, i: u32) -> i16 {
    (v >> (16 * i)) as i16
}

/// Two-operand MMX instructions; `None` if `op` is not one.
fn mmx(op: u8, a: u64, b: u64) -> Option<u64> {
    let count = b.min(64) as u32;
    let interleave = |size: u32, high: bool| {
        let (a, b) = if high { (a >> 32, b >> 32) } else { (a, b) };
        let mask = (1u64 << size) - 1;
        (0..32 / size).fold(0, |r, i| {
            let pair = (a >> (size * i) & mask) | (b >> (size * i) & mask) << size;
            r | pair << (2 * size * i)
        })
    };
    let pack = |f: &dyn Fn(i16) -> u8| {
        u64::from_le_bytes(std::array::from_fn(|i| {
            f(word(if i < 4 { a } else { b }, i as u32 & 3))
        }))
    };
    let s8 = |f: fn(i8, i8) -> i8| bytes(a, b, |x, y| f(x as i8, y as i8) as u8);
    let s16 = |f: fn(i16, i16) -> i16| words(a, b, |x, y| f(x as i16, y as i16) as u16);
    Some(match op {
        0x60 => interleave(8, false),
        0x61 => interleave(16, false),
        0x62 => interleave(32, false),
        0x63 => pack(&|v| v.clamp(-128, 127) as u8),
        0x64 => bytes(a, b, |x, y| all(x as i8 > y as i8)),
        0x65 => words(a, b, |x, y| all(x as i16 > y as i16)),
        0x66 => dwords(a, b, |x, y| all(x as i32 > y as i32)),
        0x67 => pack(&|v| v.clamp(0, 255) as u8),
        0x68 => interleave(8, true),
        0x69 => interleave(16, true),
        0x6a => interleave(32, true),
        0x6b => {
            let sat = |v: u32| (v as i32).clamp(-32768, 32767) as u16;
            [a as u32, (a >> 32) as u32, b as u32, (b >> 32) as u32]
                .into_iter()
                .rev()
                .fold(0, |r, v| r << 16 | u64::from(sat(v)))
        }
        0x74 => bytes(a, b, |x, y| all(x == y)),
        0x75 => words(a, b, |x, y| all(x == y)),
        0x76 => dwords(a, b, |x, y| all(x == y)),
        0xd1 => words(a, 0, |x, _| x.checked_shr(count).unwrap_or(0)),
        0xd2 => dwords(a, 0, |x, _| x.checked_shr(count).unwrap_or(0)),
        0xd3 => a.checked_shr(count).unwrap_or(0),
        0xd5 => words(a, b, u16::wrapping_mul),
        0xd8 => bytes(a, b, u8::saturating_sub),
        0xd9 => words(a, b, u16::saturating_sub),
        0xda => bytes(a, b, u8::min),
        0xdb => a & b,
        0xdc => bytes(a, b, u8::saturating_add),
        0xdd => words(a, b, u16::saturating_add),
        0xde => bytes(a, b, u8::max),
        0xdf => !a & b,
        0xe0 => bytes(a, b, |x, y| ((u16::from(x) + u16::from(y) + 1) >> 1) as u8),
        0xe1 => words(a, 0, |x, _| (x as i16 >> count.min(15)) as u16),
        0xe2 => dwords(a, 0, |x, _| (x as i32 >> count.min(31)) as u32),
        0xe3 => words(a, b, |x, y| ((u32::from(x) + u32::from(y) + 1) >> 1) as u16),
        0xe4 => words(a, b, |x, y| ((u32::from(x) * u32::from(y)) >> 16) as u16),
        0xe5 => s16(|x, y| ((i32::from(x) * i32::from(y)) >> 16) as i16),
        0xe8 => s8(i8::saturating_sub),
        0xe9 => s16(i16::saturating_sub),
        0xea => s16(i16::min),
        0xeb => a | b,
        0xec => s8(i8::saturating_add),
        0xed => s16(i16::saturating_add),
        0xee => s16(i16::max),
        0xef => a ^ b,
        0xf1 => words(a, 0, |x, _| x.checked_shl(count).unwrap_or(0)),
        0xf2 => dwords(a, 0, |x, _| x.checked_shl(count).unwrap_or(0)),
        0xf3 => a.checked_shl(count).unwrap_or(0),
        0xf5 => {
            let sum = |i| {
                let product = |i| i32::from(word(a, i)) * i32::from(word(b, i));
                product(i).wrapping_add(product(i + 1)) as u32
            };
            u64::from(sum(0)) | u64::from(sum(2)) << 32
        }
        0xf6 => {
            let (a, b) = (a.to_le_bytes(), b.to_le_bytes());
            a.iter().zip(b).map(|(a, b)| u64::from(a.abs_diff(b))).sum()
        }
        0xf8 => bytes(a, b, u8::wrapping_sub),
        0xf9 => words(a, b, u16::wrapping_sub),
        0xfa => dwords(a, b, u32::wrapping_sub),
        0xfc => bytes(a, b, u8::wrapping_add),
        0xfd => words(a, b, u16::wrapping_add),
        0xfe => dwords(a, b, u32::wrapping_add),
        _ => return None,
    })
}

/// Quiet NaN from the first NaN operand, or the default NaN.
fn nan(a: u32, b: u32) -> u32 {
    let is_nan = |v: u32| v & 0x7fff_ffff > 0x7f80_0000;
    if is_nan(a) {
        a | 0x40_0000
    } else if is_nan(b) {
        b | 0x40_0000
    } else {
        0xffc0_0000
    }
}

fn float_op(op: u8, a: u32, b: u32) -> u32 {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    let r = match op {
        0x51 => y.sqrt(),
        0x52 => 1.0 / y.sqrt(),
        0x53 => 1.0 / y,
        0x54 => return a & b,
        0x55 => return !a & b,
        0x56 => return a | b,
        0x57 => return a ^ b,
        0x58 => x + y,
        0x59 => x * y,
        0x5c => x - y,
        // MIN and MAX return the second operand for NaNs and equal values.
        0x5d => return if x < y { a } else { b },
        0x5e => x / y,
        _ => return if x > y { a } else { b },
    };
    if r.is_nan() {
        return if op < 0x54 { nan(b, b) } else { nan(a, b) };
    }
    r.to_bits()
}

fn compare(predicate: u8, a: u32, b: u32) -> u32 {
    let (x, y) = (f32::from_bits(a), f32::from_bits(b));
    let r = match predicate & 3 {
        0 => x == y,
        1 => x < y,
        2 => x <= y,
        _ => x.is_nan() || y.is_nan(),
    };
    all(r != (predicate & 4 != 0))
}

impl Cpu {
    fn mm(&self, n: u8) -> u64 {
        self.fpu.regs[usize::from(n)].mantissa
    }

    fn set_mm(&mut self, n: u8, v: u64) {
        self.fpu.regs[usize::from(n)] = F80 {
            mantissa: v,
            se: 0xffff,
        };
    }

    /// Every MMX instruction but EMMS resets the stack and marks it full.
    fn enter_mmx(&mut self) {
        self.fpu.top = 0;
        self.fpu.valid = 0xff;
    }

    fn read_mm<B: Bus>(&mut self, bus: &mut B, i: &Insn, rm: Rm) -> R<u64> {
        match rm {
            Rm::Reg(n) => Ok(self.mm(n)),
            Rm::Mem(s, o) => {
                let [a, b] = self.read_dwords(bus, i, (s, o))?;
                Ok(u64::from(a) | u64::from(b) << 32)
            }
        }
    }

    /// Read an XMM operand: one dword if `scalar`, else 16 aligned bytes.
    fn read_xmm<B: Bus>(&mut self, bus: &mut B, i: &Insn, rm: Rm, scalar: bool) -> R<Xmm> {
        match rm {
            Rm::Reg(n) => Ok(self.fpu.xmm[usize::from(n)]),
            Rm::Mem(s, o) if scalar => Ok([self.read_mem(bus, s, o, 4)?, 0, 0, 0]),
            Rm::Mem(s, o) => {
                self.check_aligned(s, o)?;
                self.read_dwords(bus, i, (s, o))
            }
        }
    }

    fn check_aligned(&self, s: usize, o: u32) -> R<()> {
        if self.segs[s].base.wrapping_add(o) & 15 != 0 {
            return Err(gp(0));
        }
        Ok(())
    }

    fn float_to_int(&self, v: u32, truncate: bool) -> u32 {
        let rc = if truncate {
            3
        } else {
            (self.mxcsr >> 13 & 3) as u16
        };
        F80::from_f32_bits(v)
            .to_i64(rc)
            .and_then(|n| i32::try_from(n).ok())
            .map_or(0x8000_0000, |n| n as u32)
    }

    pub(crate) fn simd<B: Bus>(&mut self, bus: &mut B, i: &Insn, op: u8) -> R<()> {
        let sse = matches!(op, 0x10..=0x17 | 0x28..=0x2f | 0x50..=0x5f | 0xc2 | 0xc6);
        if self.cr0 & CR0_EM != 0 || (sse && self.cr4 & CR4_OSFXSR == 0) {
            return Err(ud());
        }
        if self.cr0 & CR0_TS != 0 {
            return Err(Fault::Exception(NM, None));
        }
        let prefix = match i.rep {
            0 if i.op32 == self.segs[CS].big() => "",
            0 => "66 ",
            0xF2 => "f2 ",
            _ => "f3 ",
        };
        let scalar_form = matches!(op, 0x10 | 0x11 | 0x2a | 0x2c | 0x2d | 0xc2)
            || matches!(op, 0x51..=0x53 | 0x58 | 0x59 | 0x5c..=0x5f);
        if !(prefix.is_empty() || (prefix == "f3 " && scalar_form)) {
            return Err(Fault::Unimpl(
                format!("SSE2 opcode {prefix}0f {op:02x}").into(),
            ));
        }
        if sse {
            self.sse(bus, i, op, prefix == "f3 ")
        } else {
            self.mmx_insn(bus, i, op)
        }
    }

    fn mmx_insn<B: Bus>(&mut self, bus: &mut B, i: &Insn, op: u8) -> R<()> {
        if op == 0x77 {
            self.fpu.top = 0;
            self.fpu.valid = 0;
            return Ok(());
        }
        let m = self.modrm(bus, i)?;
        match op {
            0x6e => {
                let v = self.read_rm(bus, 4, m.rm)?;
                self.set_mm(m.reg, v.into());
            }
            0x7e => self.write_rm(bus, 4, m.rm, self.mm(m.reg) as u32)?,
            0x6f => {
                let v = self.read_mm(bus, i, m.rm)?;
                self.set_mm(m.reg, v);
            }
            0x7f | 0xe7 => {
                let v = self.mm(m.reg);
                match m.rm {
                    Rm::Reg(_) if op == 0xe7 => return Err(ud()),
                    Rm::Reg(n) => self.set_mm(n, v),
                    Rm::Mem(s, o) => {
                        self.write_dwords(bus, i, (s, o), &[v as u32, (v >> 32) as u32])?;
                    }
                }
            }
            0x70 => {
                let v = self.read_mm_imm(bus, i, m.rm)?;
                let r = (0..4).fold(0, |r, n| {
                    let pick = u32::from(v.1 >> (2 * n) & 3);
                    r | u64::from(word(v.0, pick) as u16) << (16 * n)
                });
                self.set_mm(m.reg, r);
            }
            0x71..=0x73 => {
                let Rm::Reg(n) = m.rm else { return Err(ud()) };
                let count = self.fetch8(bus)?;
                let shift = match (op, m.reg) {
                    (_, 2) => 0xd0 + (op & 3),
                    (0x71 | 0x72, 4) => 0xe0 + (op & 3),
                    (_, 6) => 0xf0 + (op & 3),
                    _ => return Err(ud()),
                };
                let r = mmx(shift, self.mm(n), count.into()).expect("shift opcode");
                self.set_mm(n, r);
            }
            0xc4 => {
                let v = self.read_rm(bus, 2, m.rm)?;
                let at = u32::from(self.fetch8(bus)? & 3) * 16;
                let r = self.mm(m.reg) & !(0xffff << at) | u64::from(v & 0xffff) << at;
                self.set_mm(m.reg, r);
            }
            0xc5 => {
                let Rm::Reg(n) = m.rm else { return Err(ud()) };
                let at = u32::from(self.fetch8(bus)? & 3);
                self.set_reg(4, m.reg, u32::from(word(self.mm(n), at) as u16));
            }
            0xd7 => {
                let Rm::Reg(n) = m.rm else { return Err(ud()) };
                let v = self.mm(n).to_le_bytes();
                let mask = (0..8).fold(0, |r, i| r | u32::from(v[i] >> 7) << i);
                self.set_reg(4, m.reg, mask);
            }
            0xf7 => {
                let Rm::Reg(n) = m.rm else { return Err(ud()) };
                let (v, mask) = (self.mm(m.reg).to_le_bytes(), self.mm(n).to_le_bytes());
                let seg = i.seg.unwrap_or(DS);
                for b in (0..8).filter(|&b| mask[b] & 0x80 != 0) {
                    let off = self.regs[EDI].wrapping_add(b as u32) & i.addr_mask();
                    self.write_mem(bus, seg, off, 1, v[b].into())?;
                }
            }
            _ => {
                let b = self.read_mm(bus, i, m.rm)?;
                let r = mmx(op, self.mm(m.reg), b).ok_or_else(ud)?;
                self.set_mm(m.reg, r);
            }
        }
        self.enter_mmx();
        Ok(())
    }

    /// An MMX operand followed by an immediate byte.
    fn read_mm_imm<B: Bus>(&mut self, bus: &mut B, i: &Insn, rm: Rm) -> R<(u64, u8)> {
        let imm = self.fetch8(bus)?;
        Ok((self.read_mm(bus, i, rm)?, imm))
    }

    fn sse<B: Bus>(&mut self, bus: &mut B, i: &Insn, op: u8, scalar: bool) -> R<()> {
        let m = self.modrm(bus, i)?;
        let reg = usize::from(m.reg);
        match op {
            0x10 | 0x28 => {
                let v = match m.rm {
                    Rm::Reg(n) if scalar => {
                        let mut v = self.fpu.xmm[reg];
                        v[0] = self.fpu.xmm[usize::from(n)][0];
                        v
                    }
                    Rm::Mem(s, o) if op == 0x10 && !scalar => self.read_dwords(bus, i, (s, o))?,
                    rm => self.read_xmm(bus, i, rm, scalar)?,
                };
                self.fpu.xmm[reg] = v;
            }
            0x11 | 0x29 | 0x2b => {
                let v = self.fpu.xmm[reg];
                match m.rm {
                    Rm::Reg(_) if op == 0x2b => return Err(ud()),
                    Rm::Reg(n) if scalar => self.fpu.xmm[usize::from(n)][0] = v[0],
                    Rm::Reg(n) => self.fpu.xmm[usize::from(n)] = v,
                    Rm::Mem(s, o) => {
                        if op != 0x11 {
                            self.check_aligned(s, o)?;
                        }
                        self.write_dwords(bus, i, (s, o), &v[..if scalar { 1 } else { 4 }])?;
                    }
                }
            }
            // MOVLPS, MOVHPS and the register forms MOVHLPS, MOVLHPS.
            0x12 | 0x16 => {
                let v: [u32; 2] = match m.rm {
                    Rm::Reg(n) => {
                        let x = self.fpu.xmm[usize::from(n)];
                        if op == 0x12 {
                            [x[2], x[3]]
                        } else {
                            [x[0], x[1]]
                        }
                    }
                    Rm::Mem(s, o) => self.read_dwords(bus, i, (s, o))?,
                };
                let at = if op == 0x12 { 0 } else { 2 };
                self.fpu.xmm[reg][at..at + 2].copy_from_slice(&v);
            }
            0x13 | 0x17 => {
                let at = if op == 0x13 { 0 } else { 2 };
                let v = self.fpu.xmm[reg];
                self.write_dwords(bus, i, m.mem()?, &v[at..at + 2])?;
            }
            0x14 | 0x15 => {
                let (a, b) = (self.fpu.xmm[reg], self.read_xmm(bus, i, m.rm, false)?);
                let n = if op == 0x14 { 0 } else { 2 };
                self.fpu.xmm[reg] = [a[n], b[n], a[n + 1], b[n + 1]];
            }
            0x2a if scalar => {
                let v = self.read_rm(bus, 4, m.rm)? as i32;
                self.fpu.xmm[reg][0] = (v as f32).to_bits();
            }
            0x2a => {
                let v = self.read_mm(bus, i, m.rm)?;
                self.fpu.xmm[reg][0] = (v as i32 as f32).to_bits();
                self.fpu.xmm[reg][1] = ((v >> 32) as i32 as f32).to_bits();
                self.enter_mmx();
            }
            0x2c | 0x2d => {
                let truncate = op == 0x2c;
                let v: [u32; 2] = match m.rm {
                    Rm::Reg(n) => {
                        let x = self.fpu.xmm[usize::from(n)];
                        [x[0], x[1]]
                    }
                    Rm::Mem(s, o) if scalar => [self.read_mem(bus, s, o, 4)?, 0],
                    Rm::Mem(s, o) => self.read_dwords(bus, i, (s, o))?,
                };
                let r = v.map(|v| self.float_to_int(v, truncate));
                if scalar {
                    self.set_reg(4, m.reg, r[0]);
                } else {
                    self.set_mm(m.reg, u64::from(r[0]) | u64::from(r[1]) << 32);
                    self.enter_mmx();
                }
            }
            0x2e | 0x2f => {
                let b = f32::from_bits(self.read_xmm(bus, i, m.rm, true)?[0]);
                let a = f32::from_bits(self.fpu.xmm[reg][0]);
                self.eflags &= !(CF | PF | AF | ZF | SF | OF);
                self.eflags |= match a.partial_cmp(&b) {
                    None => CF | PF | ZF,
                    Some(std::cmp::Ordering::Less) => CF,
                    Some(std::cmp::Ordering::Equal) => ZF,
                    Some(std::cmp::Ordering::Greater) => 0,
                };
            }
            0x50 => {
                let Rm::Reg(n) = m.rm else { return Err(ud()) };
                let x = self.fpu.xmm[usize::from(n)];
                let mask = (0..4).fold(0, |r, i| r | x[i] >> 31 << i);
                self.set_reg(4, m.reg, mask);
            }
            0x51..=0x59 | 0x5c..=0x5f => {
                let (a, b) = (self.fpu.xmm[reg], self.read_xmm(bus, i, m.rm, scalar)?);
                for n in 0..if scalar { 1 } else { 4 } {
                    self.fpu.xmm[reg][n] = float_op(op, a[n], b[n]);
                }
            }
            0xc2 | 0xc6 => {
                let imm = self.fetch8(bus)?;
                let (a, b) = (self.fpu.xmm[reg], self.read_xmm(bus, i, m.rm, scalar)?);
                if op == 0xc6 {
                    let pick = |n: u8| usize::from(imm >> (2 * n) & 3);
                    self.fpu.xmm[reg] = [a[pick(0)], a[pick(1)], b[pick(2)], b[pick(3)]];
                } else {
                    for n in 0..if scalar { 1 } else { 4 } {
                        self.fpu.xmm[reg][n] = compare(imm, a[n], b[n]);
                    }
                }
            }
            _ => return Err(ud()),
        }
        Ok(())
    }
}
