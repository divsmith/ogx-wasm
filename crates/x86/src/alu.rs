//! Integer arithmetic and EFLAGS computation. `size` is the operand size in bytes.

use crate::flags::*;

pub(crate) fn mask(size: u8) -> u32 {
    match size {
        1 => 0xFF,
        2 => 0xFFFF,
        _ => 0xFFFF_FFFF,
    }
}

pub(crate) fn sign_bit(size: u8) -> u32 {
    1 << (u32::from(size) * 8 - 1)
}

pub(crate) fn sext(v: u32, size: u8) -> u32 {
    match size {
        1 => v as u8 as i8 as u32,
        2 => v as u16 as i16 as u32,
        _ => v,
    }
}

fn set(f: &mut u32, bit: u32, on: bool) {
    if on {
        *f |= bit;
    } else {
        *f &= !bit;
    }
}

/// SF, ZF and PF from a result.
pub(crate) fn szp(f: &mut u32, size: u8, r: u32) {
    set(f, ZF, r & mask(size) == 0);
    set(f, SF, r & sign_bit(size) != 0);
    set(f, PF, (r as u8).count_ones().is_multiple_of(2));
}

pub(crate) fn add(f: &mut u32, size: u8, a: u32, b: u32, carry: u32) -> u32 {
    let m = mask(size);
    let (a, b) = (a & m, b & m);
    let wide = u64::from(a) + u64::from(b) + u64::from(carry);
    let r = wide as u32 & m;
    set(f, CF, wide > u64::from(m));
    set(f, AF, (a ^ b ^ r) & 0x10 != 0);
    set(f, OF, (a ^ r) & (b ^ r) & sign_bit(size) != 0);
    szp(f, size, r);
    r
}

pub(crate) fn sub(f: &mut u32, size: u8, a: u32, b: u32, borrow: u32) -> u32 {
    let m = mask(size);
    let (a, b) = (a & m, b & m);
    let r = a.wrapping_sub(b).wrapping_sub(borrow) & m;
    set(f, CF, u64::from(b) + u64::from(borrow) > u64::from(a));
    set(f, AF, (a ^ b ^ r) & 0x10 != 0);
    set(f, OF, (a ^ b) & (a ^ r) & sign_bit(size) != 0);
    szp(f, size, r);
    r
}

pub(crate) fn logic(f: &mut u32, size: u8, r: u32) -> u32 {
    let r = r & mask(size);
    *f &= !(CF | OF | AF);
    szp(f, size, r);
    r
}

/// The eight operations of opcodes 00-3F and group 1: ADD OR ADC SBB AND SUB XOR CMP.
pub(crate) fn group1(f: &mut u32, op: u8, size: u8, a: u32, b: u32) -> u32 {
    let c = *f & CF;
    match op {
        0 => add(f, size, a, b, 0),
        1 => logic(f, size, a | b),
        2 => add(f, size, a, b, c),
        3 => sub(f, size, a, b, c),
        4 => logic(f, size, a & b),
        6 => logic(f, size, a ^ b),
        _ => sub(f, size, a, b, 0), // SUB, CMP
    }
}

/// INC/DEC: like ADD/SUB 1 but CF is preserved.
pub(crate) fn incdec(f: &mut u32, size: u8, a: u32, dec: bool) -> u32 {
    let cf = *f & CF;
    let r = if dec {
        sub(f, size, a, 1, 0)
    } else {
        add(f, size, a, 1, 0)
    };
    *f = (*f & !CF) | cf;
    r
}

/// Group 2: ROL ROR RCL RCR SHL SHR SHL SAR. `count` is the raw count.
pub(crate) fn shift(f: &mut u32, op: u8, size: u8, val: u32, count: u32) -> u32 {
    let m = mask(size);
    let bits = u32::from(size) * 8;
    let top = sign_bit(size);
    let val = val & m;
    let n = count & 31;
    if n == 0 {
        return val;
    }
    match op {
        0 | 1 => {
            let k = n % bits;
            let r = if k == 0 {
                val
            } else if op == 0 {
                ((val << k) | (val >> (bits - k))) & m
            } else {
                ((val >> k) | (val << (bits - k))) & m
            };
            let (cf, of) = if op == 0 {
                let cf = r & 1 != 0;
                (cf, (r & top != 0) ^ cf)
            } else {
                (r & top != 0, (r ^ (r << 1)) & top != 0)
            };
            set(f, CF, cf);
            set(f, OF, of);
            r
        }
        2 | 3 => {
            // Rotate through carry: a (bits+1)-bit rotation.
            let k = n % (bits + 1);
            let width = bits + 1;
            let wide_mask = (1u64 << width) - 1;
            let v = u64::from(val) | (u64::from(*f & CF) << bits);
            let w = if k == 0 {
                v
            } else if op == 2 {
                ((v << k) | (v >> (width - k))) & wide_mask
            } else {
                ((v >> k) | (v << (width - k))) & wide_mask
            };
            let r = w as u32 & m;
            let cf = (w >> bits) & 1 != 0;
            let of = if op == 2 {
                (r & top != 0) ^ cf
            } else {
                (r ^ (r << 1)) & top != 0
            };
            set(f, CF, cf);
            set(f, OF, of);
            r
        }
        _ => {
            let (r, cf, of) = match op {
                4 | 6 => {
                    let wide = u64::from(val) << n;
                    let r = wide as u32 & m;
                    let cf = (wide >> bits) & 1 != 0;
                    (r, cf, cf ^ (r & top != 0))
                }
                5 => {
                    let r = val >> n;
                    let cf = (val >> (n - 1)) & 1 != 0;
                    (r, cf, val & top != 0)
                }
                _ => {
                    let s = sext(val, size) as i32;
                    let r = (s >> n) as u32 & m;
                    let cf = (s >> (n - 1)) & 1 != 0;
                    (r, cf, false)
                }
            };
            set(f, CF, cf);
            set(f, OF, of);
            *f &= !AF;
            szp(f, size, r);
            r
        }
    }
}

/// SHLD (`right` false) and SHRD.
pub(crate) fn double_shift(
    f: &mut u32,
    size: u8,
    dst: u32,
    src: u32,
    count: u32,
    right: bool,
) -> u32 {
    let m = mask(size);
    let bits = u32::from(size) * 8;
    let n = count & 31;
    let dst = dst & m;
    let src = src & m;
    if n == 0 {
        return dst;
    }
    // Counts above the operand size are undefined; a dst:src:dst pattern matches P6 behaviour.
    let (r, cf) = if size == 4 {
        let (d, s) = (u64::from(dst), u64::from(src));
        if right {
            let v = (s << 32) | d;
            ((v >> n) as u32, (v >> (n - 1)) & 1 != 0)
        } else {
            let v = (d << 32) | s;
            (((v << n) >> 32) as u32, (v >> (64 - n)) & 1 != 0)
        }
    } else {
        let (d, s) = (u64::from(dst), u64::from(src));
        if right {
            let v = (d << 32) | (s << 16) | d;
            ((v >> n) as u32 & m, (v >> (n - 1)) & 1 != 0)
        } else {
            let v = (d << 32) | (s << 16) | d;
            (((v << n) >> 32) as u32 & m, (v >> (32 + bits - n)) & 1 != 0)
        }
    };
    set(f, CF, cf);
    set(f, OF, (r ^ dst) & sign_bit(size) != 0);
    *f &= !AF;
    szp(f, size, r);
    r
}

/// Unsigned (MUL) or signed (IMUL) multiply returning (low, high). Sets CF and OF when the
/// high half is significant; the other status flags are architecturally undefined.
pub(crate) fn mul(f: &mut u32, size: u8, a: u32, b: u32, signed: bool) -> (u32, u32) {
    let bits = u32::from(size) * 8;
    let m = mask(size);
    let product = if signed {
        (i64::from(sext(a & m, size) as i32) * i64::from(sext(b & m, size) as i32)) as u64
    } else {
        u64::from(a & m) * u64::from(b & m)
    };
    let lo = product as u32 & m;
    let hi = (product >> bits) as u32 & m;
    let overflow = if signed {
        product as i64 != i64::from(sext(lo, size) as i32)
    } else {
        hi != 0
    };
    szp(f, size, lo);
    *f &= !AF;
    set(f, CF, overflow);
    set(f, OF, overflow);
    (lo, hi)
}

/// DIV/IDIV of hi:lo by d, returning (quotient, remainder), or None for #DE.
pub(crate) fn div(size: u8, hi: u32, lo: u32, d: u32, signed: bool) -> Option<(u32, u32)> {
    let bits = u32::from(size) * 8;
    let m = mask(size);
    let n = (u64::from(hi & m) << bits) | u64::from(lo & m);
    if signed {
        let shift = 64 - 2 * bits;
        let n = ((n << shift) as i64) >> shift;
        let d = i64::from(sext(d & m, size) as i32);
        let q = n.checked_div(d)?;
        let r = n.checked_rem(d)?;
        let min = -(1i64 << (bits - 1));
        let max = (1i64 << (bits - 1)) - 1;
        if q < min || q > max {
            return None;
        }
        Some((q as u32 & m, r as u32 & m))
    } else {
        let d = u64::from(d & m);
        let q = n.checked_div(d)?;
        if q > u64::from(m) {
            return None;
        }
        Some((q as u32, (n % d) as u32))
    }
}

/// Condition codes of Jcc, SETcc and CMOVcc.
pub(crate) fn condition(f: u32, cc: u8) -> bool {
    let less = (f & SF != 0) != (f & OF != 0);
    let r = match cc >> 1 {
        0 => f & OF != 0,
        1 => f & CF != 0,
        2 => f & ZF != 0,
        3 => f & (CF | ZF) != 0,
        4 => f & SF != 0,
        5 => f & PF != 0,
        6 => less,
        _ => less || f & ZF != 0,
    };
    r != (cc & 1 != 0)
}
