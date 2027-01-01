//! x87 instructions, and FXSAVE/FXRSTOR.
//!
//! Limits, all acceptable with the Xbox kernel's default control word (53-bit
//! precision, nearest rounding, exceptions masked): arithmetic has `f64`
//! precision even in 64-bit mode, rounding modes affect only conversions to
//! integers and memory formats, and unmasked exceptions are not delivered.

use crate::exec::{Insn, Rm};
use crate::f80::{Class, F80};
use crate::flags::{AF, CF, OF, PF, SF, ZF};
use crate::*;
use std::f64::consts;

const C0: u16 = 0x0100;
const C1: u16 = 0x0200;
const C2: u16 = 0x0400;
const C3: u16 = 0x4000;
const CONDITIONS: u16 = C0 | C1 | C2 | C3;
const INVALID: u16 = 0x01;
const ZERO_DIVIDE: u16 = 0x04;
const STACK_FAULT: u16 = 0x40;

#[derive(Clone)]
pub struct Fpu {
    /// Physical registers; MMX registers are their mantissas.
    pub regs: [F80; 8],
    /// Bit n set: physical register n holds a value.
    pub valid: u8,
    pub control: u16,
    /// Status word without the top-of-stack field.
    pub status: u16,
    pub top: u8,
    pub opcode: u16,
    pub ip: (u16, u32),
    pub data: (u16, u32),
    pub xmm: [[u32; 4]; 8],
}

impl Default for Fpu {
    fn default() -> Self {
        Fpu {
            regs: [F80::default(); 8],
            valid: 0,
            control: 0x037f,
            status: 0,
            top: 0,
            opcode: 0,
            ip: (0, 0),
            data: (0, 0),
            xmm: [[0; 4]; 8],
        }
    }
}

impl Fpu {
    fn init(&mut self) {
        *self = Fpu {
            regs: self.regs,
            xmm: self.xmm,
            ..Fpu::default()
        };
    }

    fn rc(&self) -> u16 {
        self.control >> 10 & 3
    }

    fn status_word(&self) -> u16 {
        self.status | u16::from(self.top) << 11
    }

    fn set_status_word(&mut self, v: u16) {
        self.status = v & !0x3800;
        self.top = (v >> 11 & 7) as u8;
    }

    fn slot(&self, i: u8) -> usize {
        usize::from((self.top + i) & 7)
    }

    fn full(&self, i: u8) -> bool {
        self.valid >> self.slot(i) & 1 != 0
    }

    fn get(&mut self, i: u8) -> F80 {
        if self.full(i) {
            self.regs[self.slot(i)]
        } else {
            self.status = self.status & !C1 | INVALID | STACK_FAULT;
            F80::INDEFINITE
        }
    }

    fn set(&mut self, i: u8, v: F80) {
        let s = self.slot(i);
        self.regs[s] = v;
        self.valid |= 1 << s;
    }

    fn push(&mut self, v: F80) {
        self.top = self.top.wrapping_sub(1) & 7;
        let v = if self.full(0) {
            self.status |= INVALID | STACK_FAULT | C1;
            F80::INDEFINITE
        } else {
            self.status &= !C1;
            v
        };
        self.set(0, v);
    }

    fn pop(&mut self) {
        self.valid &= !(1 << self.slot(0));
        self.top = (self.top + 1) & 7;
    }

    fn tags(&self) -> u16 {
        (0..8).fold(0, |t, n| {
            let tag = if self.valid >> n & 1 == 0 {
                3
            } else {
                self.regs[n].tag()
            };
            t | tag << (2 * n)
        })
    }

    fn set_tags(&mut self, tags: u16) {
        self.valid = (0..8).fold(0, |v, n| v | u8::from(tags >> (2 * n) & 3 != 3) << n);
    }

    /// Round an arithmetic result to the precision-control setting.
    fn result(&self, v: f64) -> F80 {
        let mut bits = v.to_bits();
        if self.control >> 8 & 3 == 0 && v.is_finite() {
            // Round the significand to 24 bits, ties to even; the exponent keeps its range.
            const DROPPED: u64 = (1 << 29) - 1;
            bits = (bits + (DROPPED >> 1) + (bits >> 29 & 1)) & !DROPPED;
        }
        F80::from_f64_bits(bits)
    }

    /// Operation by the ModRM reg field: add, mul, -, -, sub, subr, div, divr.
    fn arith(&mut self, op: u8, a: F80, b: F80) -> F80 {
        self.status &= !C1;
        if let Some(n) = self.nan_of(a, b) {
            return n;
        }
        let (x, y) = (a.to_f64(), b.to_f64());
        let (x, y) = if op & 1 != 0 && op >= 4 {
            (y, x)
        } else {
            (x, y)
        };
        let r = match op {
            0 => x + y,
            1 => x * y,
            4 | 5 => x - y,
            _ => {
                if y == 0.0 && x.is_finite() && x != 0.0 {
                    self.status |= ZERO_DIVIDE;
                }
                x / y
            }
        };
        self.checked(r, &[])
    }

    /// The NaN an operation on `a` and `b` returns, if either is one: made
    /// quiet, and the one with the larger significand if both are.
    fn nan_of(&mut self, a: F80, b: F80) -> Option<F80> {
        let class = (a.class(), b.class());
        if class.0 == Class::Unsupported || class.1 == Class::Unsupported {
            self.status |= INVALID;
            return Some(F80::INDEFINITE);
        }
        let nans = (class.0 == Class::Nan, class.1 == Class::Nan);
        if (nans.0 && a.mantissa >> 62 != 3) || (nans.1 && b.mantissa >> 62 != 3) {
            self.status |= INVALID;
        }
        let pick = match nans {
            (false, false) => return None,
            (true, false) => a,
            (false, true) => b,
            _ if a.mantissa != b.mantissa => {
                if a.mantissa > b.mantissa {
                    a
                } else {
                    b
                }
            }
            _ => {
                if a.negative() {
                    b
                } else {
                    a
                }
            }
        };
        Some(F80 {
            mantissa: pick.mantissa | 1 << 62,
            ..pick
        })
    }

    /// A NaN that no operand supplied is an invalid operation.
    fn checked(&mut self, r: f64, operands: &[f64]) -> F80 {
        if r.is_nan() {
            if let Some(n) = operands.iter().find(|v| v.is_nan()) {
                return F80::from_f64_bits(n.to_bits());
            }
            self.status |= INVALID;
            return F80::INDEFINITE;
        }
        self.result(r)
    }

    /// Compare exactly: (less, equal, unordered).
    fn order(&mut self, a: F80, b: F80, quiet: bool) -> (bool, bool, bool) {
        let nan = |v: F80| matches!(v.class(), Class::Nan | Class::Unsupported);
        if nan(a) || nan(b) {
            let signalling = |v: F80| nan(v) && v.mantissa >> 62 != 3;
            if !quiet || signalling(a) || signalling(b) {
                self.status |= INVALID;
            }
            return (false, false, true);
        }
        let key = |v: F80| {
            let m = i128::from(v.se & 0x7fff) << 64 | i128::from(v.mantissa);
            if v.negative() { -m } else { m }
        };
        (key(a) < key(b), key(a) == key(b), false)
    }

    fn compare(&mut self, a: F80, b: F80, quiet: bool) {
        let (less, equal, unordered) = self.order(a, b, quiet);
        self.status &= !CONDITIONS;
        self.status |= match (less, equal, unordered) {
            (_, _, true) => C0 | C2 | C3,
            (true, ..) => C0,
            (_, true, _) => C3,
            _ => 0,
        };
    }

    fn examine(&mut self) {
        let v = self.regs[self.slot(0)];
        self.status &= !CONDITIONS;
        if v.negative() {
            self.status |= C1;
        }
        self.status |= if !self.full(0) {
            C3 | C0
        } else {
            match v.class() {
                Class::Unsupported => 0,
                Class::Nan => C0,
                Class::Normal => C2,
                Class::Infinity => C2 | C0,
                Class::Zero => C3,
                Class::Denormal => C3 | C2,
            }
        };
    }

    /// D9 F0..FF: transcendental, remainder and stack operations.
    fn function(&mut self, op: u8) {
        if op == 0xf6 || op == 0xf7 {
            self.top = if op == 0xf6 {
                self.top.wrapping_sub(1)
            } else {
                self.top + 1
            } & 7;
            self.status &= !C1;
            return;
        }
        let v = self.get(0);
        if matches!(op, 0xf1 | 0xf3 | 0xf5 | 0xf8 | 0xf9 | 0xfd) {
            let y = self.get(1);
            if let Some(n) = self.nan_of(v, y) {
                if matches!(op, 0xf1 | 0xf3 | 0xf9) {
                    self.pop();
                }
                if matches!(op, 0xf5 | 0xf8) {
                    self.status &= !CONDITIONS;
                }
                self.set(0, n);
                return;
            }
        }
        let x = v.to_f64();
        match op {
            0xf0 => {
                let r = (x * consts::LN_2).exp_m1();
                let r = self.checked(r, &[x]);
                self.set(0, r);
            }
            0xf1 | 0xf3 | 0xf9 => {
                let y = self.get(1).to_f64();
                let r = match op {
                    0xf1 => y * x.log2(),
                    0xf3 => y.atan2(x),
                    _ => y * (x.ln_1p() / consts::LN_2),
                };
                let r = self.checked(r, &[x, y]);
                self.pop();
                self.set(0, r);
            }
            0xf2 | 0xfb | 0xfe | 0xff => {
                // Out of range: C2 set and the operand unchanged.
                if x.abs() >= 9_223_372_036_854_775_808.0 && x.is_finite() {
                    self.status |= C2;
                    return;
                }
                self.status &= !C2;
                let r = match op {
                    0xf2 => x.tan(),
                    0xff => x.cos(),
                    _ => x.sin(),
                };
                let r = self.checked(r, &[x]);
                self.set(0, r);
                match op {
                    0xf2 => self.push(F80::from_i64(1)),
                    0xfb => {
                        let c = self.checked(x.cos(), &[x]);
                        self.push(c);
                    }
                    _ => {}
                }
            }
            0xf4 => {
                let (exponent, significand) = match v.class() {
                    Class::Zero => {
                        self.status |= ZERO_DIVIDE;
                        (F80::from_f64_bits(f64::NEG_INFINITY.to_bits()), v)
                    }
                    Class::Infinity => (F80 { se: 0x7fff, ..v }, v),
                    Class::Nan | Class::Unsupported => (v, v),
                    Class::Normal | Class::Denormal => {
                        let zeros = v.mantissa.leading_zeros();
                        let e = i64::from(v.se & 0x7fff).max(1) - 16383 - i64::from(zeros);
                        let s = F80 {
                            mantissa: v.mantissa << zeros,
                            se: v.se & 0x8000 | 0x3fff,
                        };
                        (F80::from_i64(e), s)
                    }
                };
                self.set(0, exponent);
                self.push(significand);
            }
            0xf5 | 0xf8 => {
                let y = self.get(1).to_f64();
                let mut r = x % y;
                // `%` is exact, so the quotient's low bits come from a second one.
                let mut q = ((x.abs() % (y.abs() * 8.0)) / y.abs()).trunc() as u8;
                if op == 0xf5 {
                    let (rest, half) = (r.abs(), y.abs() - r.abs());
                    if rest > half || (rest == half && q & 1 == 1) {
                        r -= y.abs().copysign(x);
                        q = q.wrapping_add(1);
                    }
                }
                self.status &= !CONDITIONS;
                let r = if y.is_infinite() && x.is_finite() {
                    v
                } else {
                    for (bit, flag) in [(4, C0), (2, C3), (1, C1)] {
                        if q & bit != 0 {
                            self.status |= flag;
                        }
                    }
                    let r = if r == 0.0 { 0f64.copysign(x) } else { r };
                    self.checked(r, &[x, y])
                };
                self.set(0, r);
            }
            0xfa => {
                let r = self.checked(x.sqrt(), &[x]);
                self.set(0, r);
            }
            0xfc => {
                let r = v.round_to_integral(self.rc());
                self.set(0, r);
            }
            _ => {
                let y = self.get(1).to_f64();
                let n = y.trunc().clamp(-40_000.0, 40_000.0) as i32;
                let r = if y.is_nan() {
                    y
                } else if x == 0.0 || !x.is_finite() {
                    x
                } else {
                    // Steps stay in range so only the last can round or overflow.
                    let (mut r, mut left) = (x, n.clamp(-2200, 2200));
                    while left != 0 {
                        let step = left.clamp(-1000, 1000);
                        r *= 2f64.powi(step);
                        left -= step;
                    }
                    r
                };
                let r = self.checked(r, &[x, y]);
                self.set(0, r);
            }
        }
    }
}

fn split(v: u64) -> [u32; 2] {
    [v as u32, (v >> 32) as u32]
}

fn join(v: [u32; 2]) -> u64 {
    u64::from(v[0]) | u64::from(v[1]) << 32
}

impl Cpu {
    /// Read consecutive dwords.
    pub(crate) fn read_dwords<B: Bus, const N: usize>(
        &mut self,
        bus: &mut B,
        i: &Insn,
        (seg, off): (usize, u32),
    ) -> R<[u32; N]> {
        let mut v = [0; N];
        for (n, v) in v.iter_mut().enumerate() {
            *v = self.read_mem(bus, seg, off.wrapping_add(4 * n as u32) & i.addr_mask(), 4)?;
        }
        Ok(v)
    }

    /// Write consecutive dwords; faults leave memory untouched.
    pub(crate) fn write_dwords<B: Bus>(
        &mut self,
        bus: &mut B,
        i: &Insn,
        (seg, off): (usize, u32),
        v: &[u32],
    ) -> R<()> {
        let at = |n: usize| off.wrapping_add(4 * n as u32) & i.addr_mask();
        if v.len() > 1 {
            self.probe_write(bus, seg, at(0), 4)?;
            self.probe_write(bus, seg, at(v.len() - 1), 4)?;
        }
        for (n, &v) in v.iter().enumerate() {
            self.write_mem(bus, seg, at(n), 4, v)?;
        }
        Ok(())
    }

    fn write_word<B: Bus>(&mut self, bus: &mut B, (seg, off): (usize, u32), v: u16) -> R<()> {
        self.write_mem(bus, seg, off, 2, v.into())
    }

    /// Integer store; out-of-range values become the integer indefinite.
    fn round_to_int(&mut self, bits: u32, v: F80, rc: u16) -> u64 {
        let limit = 1i128 << (bits - 1);
        match v.to_i64(rc) {
            Some(n) if (-limit..limit).contains(&n.into()) => n as u64,
            _ => {
                self.fpu.status |= INVALID;
                1 << (bits - 1)
            }
        }
    }

    pub(crate) fn x87<B: Bus>(&mut self, bus: &mut B, i: &Insn, op: u8) -> R<()> {
        let start = self.eip;
        let byte = self.fetch8(bus)?;
        self.eip = start;
        let m = self.modrm(bus, i)?;
        if self.cr0 & (CR0_EM | CR0_TS) != 0 {
            return Err(Fault::Exception(NM, None));
        }
        let code = (op & 7, m.reg);
        let control = match m.rm {
            Rm::Mem(..) => matches!(code, (1, 4..=7) | (5, 4 | 6 | 7)),
            Rm::Reg(_) => matches!((op, byte), (0xdb, 0xe0..=0xe4) | (0xdf, 0xe0)),
        };
        match m.rm {
            Rm::Mem(s, off) => self.x87_memory(bus, i, code, (s, off))?,
            Rm::Reg(n) => self.x87_register(op, byte, m.reg, n)?,
        }
        if !control {
            self.fpu.opcode = u16::from(op & 7) << 8 | u16::from(byte);
            self.fpu.ip = (self.segs[CS].selector, self.insn_eip);
            if let Rm::Mem(s, off) = m.rm {
                self.fpu.data = (self.segs[s].selector, off);
            }
        }
        Ok(())
    }

    fn x87_memory<B: Bus>(
        &mut self,
        bus: &mut B,
        i: &Insn,
        code: (u8, u8),
        at: (usize, u32),
    ) -> R<()> {
        let rc = self.fpu.rc();
        match code {
            // Arithmetic with a float, dword, double or word operand.
            (0 | 2 | 4 | 6, reg) => {
                let b = match code.0 {
                    0 => F80::from_f32_bits(self.read_mem(bus, at.0, at.1, 4)?),
                    2 => F80::from_i64((self.read_mem(bus, at.0, at.1, 4)? as i32).into()),
                    4 => F80::from_f64_bits(join(self.read_dwords(bus, i, at)?)),
                    _ => F80::from_i64((self.read_mem(bus, at.0, at.1, 2)? as i16).into()),
                };
                let a = self.fpu.get(0);
                match reg {
                    2 => self.fpu.compare(a, b, false),
                    3 => {
                        self.fpu.compare(a, b, false);
                        self.fpu.pop();
                    }
                    _ => {
                        let r = self.fpu.arith(reg, a, b);
                        self.fpu.set(0, r);
                    }
                }
            }
            (1, 0) => {
                let v = self.read_mem(bus, at.0, at.1, 4)?;
                self.fpu.push(F80::from_f32_bits(v));
            }
            (5, 0) => {
                let v = self.read_dwords(bus, i, at)?;
                self.fpu.push(F80::from_f64_bits(join(v)));
            }
            (3, 0) => {
                let v = self.read_mem(bus, at.0, at.1, 4)? as i32;
                self.fpu.push(F80::from_i64(v.into()));
            }
            (7, 0) => {
                let v = self.read_mem(bus, at.0, at.1, 2)? as i16;
                self.fpu.push(F80::from_i64(v.into()));
            }
            (7, 5) => {
                let v = self.read_dwords(bus, i, at)?;
                self.fpu.push(F80::from_i64(join(v) as i64));
            }
            (3, 5) => {
                let m = self.read_dwords(bus, i, at)?;
                let se = self.read_mem(bus, at.0, at.1.wrapping_add(8) & i.addr_mask(), 2)?;
                self.fpu.push(F80 {
                    mantissa: join(m),
                    se: se as u16,
                });
            }
            (7, 4) => {
                let [a, b] = self.read_dwords(bus, i, at)?;
                let c = self.read_mem(bus, at.0, at.1.wrapping_add(8) & i.addr_mask(), 2)?;
                let digits = (0..18).rev().fold(0i64, |v, n| {
                    let word = if n < 8 {
                        a
                    } else if n < 16 {
                        b
                    } else {
                        c
                    };
                    v * 10 + i64::from(word >> (4 * (n & 7)) & 15)
                });
                let mut v = F80::from_i64(digits);
                v.se |= c as u16 & 0x8000;
                self.fpu.push(v);
            }
            (1 | 5, 2 | 3) | (3 | 7, 2 | 3) | (7, 7) | (3, 7) | (7, 6) => {
                let v = self.fpu.get(0);
                match code {
                    (1, _) => self.write_mem(bus, at.0, at.1, 4, v.to_f32_bits(rc))?,
                    (5, _) => self.write_dwords(bus, i, at, &split(v.to_f64_bits(rc)))?,
                    (3, 2 | 3) => {
                        let n = self.round_to_int(32, v, rc);
                        self.write_mem(bus, at.0, at.1, 4, n as u32)?;
                    }
                    (7, 2 | 3) => {
                        let n = self.round_to_int(16, v, rc);
                        self.write_word(bus, at, n as u16)?;
                    }
                    (7, 7) => {
                        let n = self.round_to_int(64, v, rc);
                        self.write_dwords(bus, i, at, &split(n))?;
                    }
                    _ => {
                        let (low, high) = if code == (3, 7) {
                            (v.mantissa, v.se)
                        } else {
                            self.round_to_bcd(v, rc)
                        };
                        let end = (at.0, at.1.wrapping_add(8) & i.addr_mask());
                        self.probe_write(bus, end.0, end.1, 2)?;
                        self.write_dwords(bus, i, at, &split(low))?;
                        self.write_word(bus, end, high)?;
                    }
                }
                self.fpu.status &= !C1;
                if code.1 != 2 {
                    self.fpu.pop();
                }
            }
            (1, 5) => self.fpu.control = self.read_mem(bus, at.0, at.1, 2)? as u16 | 0x40,
            (1, 7) => self.write_word(bus, at, self.fpu.control)?,
            (5, 7) => self.write_word(bus, at, self.fpu.status_word())?,
            (1, 4) => {
                self.load_env(bus, i, at)?;
            }
            (1, 6) => {
                self.store_env(bus, i, at)?;
                self.fpu.control |= 0x3f;
            }
            (5, 4) => {
                // Read the registers first: loading the environment moves the stack top.
                let size = if i.op32 { 28 } else { 14 };
                let mut regs = [F80::default(); 8];
                for (n, r) in regs.iter_mut().enumerate() {
                    let off = at.1.wrapping_add(size + 10 * n as u32) & i.addr_mask();
                    r.mantissa = join(self.read_dwords(bus, i, (at.0, off))?);
                    let end = off.wrapping_add(8) & i.addr_mask();
                    r.se = self.read_mem(bus, at.0, end, 2)? as u16;
                }
                self.load_env(bus, i, at)?;
                for (n, r) in regs.into_iter().enumerate() {
                    let s = self.fpu.slot(n as u8);
                    self.fpu.regs[s] = r;
                }
            }
            (5, 6) => {
                let size = if i.op32 { 28 } else { 14 };
                let last = at.1.wrapping_add(size + 76) & i.addr_mask();
                self.probe_write(bus, at.0, last, 4)?;
                self.store_env(bus, i, at)?;
                for n in 0..8 {
                    let r = self.fpu.regs[self.fpu.slot(n)];
                    let off = at.1.wrapping_add(size + 10 * u32::from(n)) & i.addr_mask();
                    self.write_dwords(bus, i, (at.0, off), &split(r.mantissa))?;
                    let end = off.wrapping_add(8) & i.addr_mask();
                    self.write_word(bus, (at.0, end), r.se)?;
                }
                self.fpu.init();
            }
            _ => return Err(ud()),
        }
        Ok(())
    }

    fn round_to_bcd(&mut self, v: F80, rc: u16) -> (u64, u16) {
        match v.to_i64(rc) {
            Some(n) if n.unsigned_abs() < 1_000_000_000_000_000_000 => {
                let mut left = n.unsigned_abs();
                let mut bcd = 0u128;
                for d in 0..18 {
                    bcd |= u128::from(left % 10) << (4 * d);
                    left /= 10;
                }
                (bcd as u64, (bcd >> 64) as u16 | v.se & 0x8000)
            }
            _ => {
                self.fpu.status |= INVALID;
                (3 << 62, 0xffff)
            }
        }
    }

    fn store_env<B: Bus>(&mut self, bus: &mut B, i: &Insn, at: (usize, u32)) -> R<()> {
        let f = &self.fpu;
        let (cw, sw, tags) = (f.control, f.status_word(), f.tags());
        let (ip, data, opcode) = (f.ip, f.data, f.opcode);
        if i.op32 {
            let words = [cw, sw, tags].map(|v| 0xffff_0000 | u32::from(v));
            let rest = [
                ip.1,
                u32::from(ip.0) | u32::from(opcode) << 16,
                data.1,
                0xffff_0000 | u32::from(data.0),
            ];
            return self.write_dwords(bus, i, at, &[&words[..], &rest].concat());
        }
        let last = at.1.wrapping_add(12) & i.addr_mask();
        self.probe_write(bus, at.0, at.1, 2)?;
        self.probe_write(bus, at.0, last, 2)?;
        let words = [cw, sw, tags, ip.1 as u16, ip.0, data.1 as u16, data.0];
        for (n, v) in words.into_iter().enumerate() {
            let off = at.1.wrapping_add(2 * n as u32) & i.addr_mask();
            self.write_word(bus, (at.0, off), v)?;
        }
        Ok(())
    }

    fn load_env<B: Bus>(&mut self, bus: &mut B, i: &Insn, at: (usize, u32)) -> R<()> {
        let v: [u32; 7] = if i.op32 {
            self.read_dwords(bus, i, at)?
        } else {
            let mut v = [0; 7];
            for (n, v) in v.iter_mut().enumerate() {
                let off = at.1.wrapping_add(2 * n as u32) & i.addr_mask();
                *v = self.read_mem(bus, at.0, off, 2)?;
            }
            v
        };
        let f = &mut self.fpu;
        f.control = v[0] as u16 | 0x40;
        f.set_status_word(v[1] as u16);
        f.set_tags(v[2] as u16);
        f.ip = (v[4] as u16, v[3]);
        if i.op32 {
            f.opcode = (v[4] >> 16) as u16 & 0x7ff;
        }
        f.data = (v[6] as u16, v[5]);
        Ok(())
    }

    fn x87_register(&mut self, op: u8, byte: u8, reg: u8, n: u8) -> R<()> {
        let f = &mut self.fpu;
        match (op, reg) {
            (0xd8, 2 | 3) | (0xdc, 2 | 3) | (0xde, 2) => {
                let (a, b) = (f.get(0), f.get(n));
                f.compare(a, b, false);
                if reg == 3 || op == 0xde {
                    f.pop();
                }
            }
            (0xd8, _) => {
                let (a, b) = (f.get(0), f.get(n));
                let r = f.arith(reg, a, b);
                f.set(0, r);
            }
            (0xde, 3) if byte == 0xd9 => {
                let (a, b) = (f.get(0), f.get(1));
                f.compare(a, b, false);
                f.pop();
                f.pop();
            }
            (0xde, 3) => return Err(ud()),
            (0xdc | 0xde, _) => {
                // The reversed forms swap when the destination is ST(i).
                let (a, b) = (f.get(n), f.get(0));
                let r = f.arith(if reg >= 4 { reg ^ 1 } else { reg }, a, b);
                f.set(n, r);
                if op == 0xde {
                    f.pop();
                }
            }
            (0xd9, 0) => {
                let v = f.get(n);
                f.push(v);
            }
            (0xd9, 1) | (0xdd, 1) | (0xdf, 1) => {
                let (a, b) = (f.get(0), f.get(n));
                f.set(0, b);
                f.set(n, a);
                f.status &= !C1;
            }
            (0xd9, 2) if byte == 0xd0 => {}
            (0xd9, 4) => match byte {
                0xe0 | 0xe1 => {
                    let mut v = f.get(0);
                    v.se = if byte == 0xe0 {
                        v.se ^ 0x8000
                    } else {
                        v.se & 0x7fff
                    };
                    f.set(0, v);
                    f.status &= !C1;
                }
                0xe4 => {
                    let v = f.get(0);
                    f.compare(v, F80::default(), false);
                }
                0xe5 => f.examine(),
                _ => return Err(ud()),
            },
            (0xd9, 5) => {
                let (se, mantissa) = match byte {
                    0xe8 => (0x3fff, 1 << 63),
                    0xe9 => (0x4000, 0xd49a_784b_cd1b_8afe), // log2 10
                    0xea => (0x3fff, 0xb8aa_3b29_5c17_f0bc), // log2 e
                    0xeb => (0x4000, 0xc90f_daa2_2168_c235), // pi
                    0xec => (0x3ffd, 0x9a20_9a84_fbcf_f799), // log10 2
                    0xed => (0x3ffe, 0xb172_17f7_d1cf_79ac), // ln 2
                    0xee => (0, 0),
                    _ => return Err(ud()),
                };
                f.push(F80 { mantissa, se });
            }
            (0xd9, 6 | 7) => f.function(byte),
            (0xda, 0..=3) | (0xdb, 0..=3) => {
                let cf = self.eflags & CF != 0;
                let zf = self.eflags & ZF != 0;
                let pf = self.eflags & PF != 0;
                let holds = [cf, zf, cf || zf, pf][usize::from(reg)];
                if holds == (op == 0xda) {
                    let v = f.get(n);
                    f.set(0, v);
                }
            }
            (0xda, 5) if byte == 0xe9 => {
                let (a, b) = (f.get(0), f.get(1));
                f.compare(a, b, true);
                f.pop();
                f.pop();
            }
            (0xdb, 4) => match byte {
                0xe2 => f.status &= 0x7f00,
                0xe3 => f.init(),
                0xe0 | 0xe1 | 0xe4 => {} // 8087/287 control, ignored
                _ => return Err(ud()),
            },
            (0xdb | 0xdf, 5 | 6) => {
                let (a, b) = (f.get(0), f.get(n));
                let (less, equal, unordered) = f.order(a, b, reg == 5);
                f.status &= !C1;
                if op == 0xdf {
                    f.pop();
                }
                self.eflags &= !(CF | PF | AF | ZF | SF | OF);
                if less || unordered {
                    self.eflags |= CF;
                }
                if equal || unordered {
                    self.eflags |= ZF;
                }
                if unordered {
                    self.eflags |= PF;
                }
            }
            (0xdd, 0) | (0xdf, 0) => {
                f.valid &= !(1 << f.slot(n));
                if op == 0xdf {
                    f.pop();
                }
            }
            (0xdd, 2 | 3) | (0xdf, 2 | 3) | (0xd9, 3) => {
                let v = f.get(0);
                f.set(n, v);
                f.status &= !C1;
                if (op, reg) != (0xdd, 2) {
                    f.pop();
                }
            }
            (0xdd, 4 | 5) => {
                let (a, b) = (f.get(0), f.get(n));
                f.compare(a, b, true);
                if reg == 5 {
                    f.pop();
                }
            }
            (0xdf, 4) if byte == 0xe0 => {
                let v = f.status_word();
                self.set_reg(2, 0, v.into());
            }
            _ => return Err(ud()),
        }
        Ok(())
    }

    /// FXSAVE and FXRSTOR.
    pub(crate) fn fxsave<B: Bus>(
        &mut self,
        bus: &mut B,
        i: &Insn,
        at: (usize, u32),
        restore: bool,
    ) -> R<()> {
        if self.cr0 & (CR0_EM | CR0_TS) != 0 {
            return Err(Fault::Exception(NM, None));
        }
        if self.segs[at.0].base.wrapping_add(at.1) & 15 != 0 {
            return Err(gp(0));
        }
        let sse = self.cr4 & CR4_OSFXSR != 0;
        if restore {
            let v: [u32; 72] = self.read_dwords(bus, i, at)?;
            if sse {
                if v[6] & !MXCSR_MASK != 0 {
                    return Err(gp(0));
                }
                self.mxcsr = v[6];
                for (x, v) in self.fpu.xmm.iter_mut().zip(v[40..].chunks_exact(4)) {
                    x.copy_from_slice(v);
                }
            }
            let f = &mut self.fpu;
            f.control = v[0] as u16 | 0x40;
            f.set_status_word((v[0] >> 16) as u16);
            f.valid = v[1] as u8;
            f.opcode = (v[1] >> 16) as u16 & 0x7ff;
            f.ip = (v[3] as u16, v[2]);
            f.data = (v[5] as u16, v[4]);
            for n in 0..8 {
                let w = &v[8 + 4 * n..];
                let s = f.slot(n as u8);
                f.regs[s] = F80 {
                    mantissa: join([w[0], w[1]]),
                    se: w[2] as u16,
                };
            }
            return Ok(());
        }
        let f = &self.fpu;
        let mut v = [0u32; 72];
        v[0] = u32::from(f.control) | u32::from(f.status_word()) << 16;
        v[1] = u32::from(f.valid) | u32::from(f.opcode) << 16;
        (v[2], v[3]) = (f.ip.1, f.ip.0.into());
        (v[4], v[5]) = (f.data.1, f.data.0.into());
        (v[6], v[7]) = (self.mxcsr, MXCSR_MASK);
        for n in 0..8 {
            let r = f.regs[f.slot(n as u8)];
            v[8 + 4 * n..10 + 4 * n].copy_from_slice(&split(r.mantissa));
            v[10 + 4 * n] = r.se.into();
        }
        for (v, x) in v[40..].chunks_exact_mut(4).zip(&f.xmm) {
            v.copy_from_slice(x);
        }
        self.write_dwords(bus, i, at, if sse { &v } else { &v[..40] })
    }
}
