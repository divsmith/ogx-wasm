//! The x87 80-bit register format. Values are stored exactly; arithmetic goes
//! through `f64` (see `fpu.rs`).

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct F80 {
    pub mantissa: u64,
    /// Sign in bit 15, biased exponent below.
    pub se: u16,
}

const BIAS: i32 = 16383;
const INTEGER: u64 = 1 << 63;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Class {
    Zero,
    Denormal,
    Normal,
    Infinity,
    Nan,
    Unsupported,
}

/// Divide by 2^shift, rounding by control `rc` (nearest, down, up, zero).
fn shift_round(m: u64, shift: u32, negative: bool, rc: u16) -> u128 {
    let m = u128::from(m);
    if shift == 0 {
        return m;
    }
    let shift = shift.min(100);
    let (q, rem, half) = (m >> shift, m & ((1 << shift) - 1), 1u128 << (shift - 1));
    let up = match rc & 3 {
        0 => rem > half || (rem == half && q & 1 == 1),
        1 => negative && rem != 0,
        2 => !negative && rem != 0,
        _ => false,
    };
    q + u128::from(up)
}

impl F80 {
    /// The QNaN produced by masked invalid operations.
    pub const INDEFINITE: F80 = F80 {
        mantissa: 3 << 62,
        se: 0xffff,
    };

    pub fn negative(self) -> bool {
        self.se & 0x8000 != 0
    }

    pub fn class(self) -> Class {
        match (self.se & 0x7fff, self.mantissa) {
            (0, 0) => Class::Zero,
            (0, _) => Class::Denormal,
            (_, m) if m & INTEGER == 0 => Class::Unsupported,
            (0x7fff, INTEGER) => Class::Infinity,
            (0x7fff, _) => Class::Nan,
            _ => Class::Normal,
        }
    }

    /// Two-bit tag word entry of a non-empty register.
    pub fn tag(self) -> u16 {
        match self.class() {
            Class::Normal => 0,
            Class::Zero => 1,
            _ => 2,
        }
    }

    /// Round to an IEEE format with the given field widths.
    fn pack(self, fraction: u32, exponent: u32, rc: u16) -> u64 {
        let sign = u64::from(self.se >> 15) << (fraction + exponent);
        let inf = ((1u64 << exponent) - 1) << fraction;
        match self.class() {
            Class::Zero => return sign,
            Class::Infinity => return sign | inf,
            Class::Nan | Class::Unsupported => {
                let payload = (self.mantissa << 1) >> (64 - fraction);
                return sign | inf | 1 << (fraction - 1) | payload;
            }
            Class::Denormal | Class::Normal => {}
        }
        let zeros = self.mantissa.leading_zeros();
        let e = i32::from(self.se & 0x7fff).max(1) - BIAS - zeros as i32;
        let biased = e + (1 << (exponent - 1)) - 1;
        let shift = 63 - fraction + (1 - biased).max(0) as u32;
        let q = shift_round(self.mantissa << zeros, shift, self.negative(), rc) as u64;
        // A carry out of the fraction moves into the exponent by itself.
        let bits = if biased >= 1 << exponent {
            inf
        } else {
            ((biased.max(1) - 1) as u64) * (1 << fraction) + q
        };
        if bits < inf {
            return sign | bits;
        }
        let to_infinity = match rc & 3 {
            0 => true,
            1 => self.negative(),
            2 => !self.negative(),
            _ => false,
        };
        sign | if to_infinity { inf } else { inf - 1 }
    }

    pub fn to_f64_bits(self, rc: u16) -> u64 {
        self.pack(52, 11, rc)
    }

    pub fn to_f32_bits(self, rc: u16) -> u32 {
        self.pack(23, 8, rc) as u32
    }

    pub fn to_f64(self) -> f64 {
        f64::from_bits(self.to_f64_bits(0))
    }

    fn unpack(bits: u64, fraction: u32, exponent: u32) -> F80 {
        let sign = ((bits >> (fraction + exponent)) as u16 & 1) << 15;
        let e = (bits >> fraction) as i32 & ((1 << exponent) - 1);
        let f = bits & ((1 << fraction) - 1);
        let bias = (1 << (exponent - 1)) - 1;
        let top = f << (63 - fraction);
        if e == 0 {
            if f == 0 {
                return F80 {
                    mantissa: 0,
                    se: sign,
                };
            }
            let zeros = top.leading_zeros();
            return F80 {
                mantissa: top << zeros,
                se: sign | (1 - bias + BIAS - zeros as i32) as u16,
            };
        }
        if e == (1 << exponent) - 1 {
            return F80 {
                mantissa: INTEGER | top | if f != 0 { 1 << 62 } else { 0 },
                se: sign | 0x7fff,
            };
        }
        F80 {
            mantissa: INTEGER | top,
            se: sign | (e - bias + BIAS) as u16,
        }
    }

    pub fn from_f64_bits(bits: u64) -> F80 {
        Self::unpack(bits, 52, 11)
    }

    pub fn from_f32_bits(bits: u32) -> F80 {
        Self::unpack(bits.into(), 23, 8)
    }

    pub fn from_i64(v: i64) -> F80 {
        if v == 0 {
            return F80::default();
        }
        let m = v.unsigned_abs();
        let zeros = m.leading_zeros();
        F80 {
            mantissa: m << zeros,
            se: if v < 0 { 0x8000 } else { 0 } | (BIAS + 63 - zeros as i32) as u16,
        }
    }

    /// Round to an integer; `None` if it does not fit in an `i64`.
    pub fn to_i64(self, rc: u16) -> Option<i64> {
        match self.class() {
            Class::Zero => return Some(0),
            Class::Denormal | Class::Normal => {}
            _ => return None,
        }
        let e = i32::from(self.se & 0x7fff) - BIAS;
        if e > 63 {
            return None;
        }
        let q = shift_round(self.mantissa, (63 - e) as u32, self.negative(), rc) as i128;
        i64::try_from(if self.negative() { -q } else { q }).ok()
    }

    /// Round to an integral value, keeping the sign of zero.
    pub fn round_to_integral(self, rc: u16) -> F80 {
        let e = i32::from(self.se & 0x7fff) - BIAS;
        if e >= 63 || matches!(self.class(), Class::Zero | Class::Unsupported) {
            return self;
        }
        let v = F80::from_i64(self.to_i64(rc).unwrap_or(i64::MIN));
        F80 {
            se: v.se & 0x7fff | self.se & 0x8000,
            ..v
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubles_and_floats_round_trip() {
        for bits in [
            0u64,
            1 << 63,
            1,
            0x000f_ffff_ffff_ffff,
            0x0010_0000_0000_0000,
            0x3ff0_0000_0000_0001,
            0x7fef_ffff_ffff_ffff,
            0x7ff0_0000_0000_0000,
            0xfff8_0000_0000_1234,
        ] {
            assert_eq!(F80::from_f64_bits(bits).to_f64_bits(0), bits, "{bits:x}");
        }
        for bits in [0u32, 1, 0x007f_ffff, 0x3f80_0001, 0x7f7f_ffff, 0xff80_0000] {
            assert_eq!(F80::from_f32_bits(bits).to_f32_bits(0), bits, "{bits:x}");
        }
    }

    #[test]
    fn narrowing_matches_hardware_rounding() {
        for d in [
            1.0 / 3.0,
            1e-40,
            3.4e38,
            3.5e38,
            1e-46,
            1.000_000_06,
            -2.5e-45f64,
        ] {
            let v = F80::from_f64_bits(d.to_bits());
            assert_eq!(v.to_f32_bits(0), (d as f32).to_bits(), "{d}");
        }
        let v = F80::from_f64_bits(3.5e38f64.to_bits());
        assert_eq!(v.to_f32_bits(3), f32::MAX.to_bits());
    }

    #[test]
    fn integers_are_exact() {
        for v in [0, 1, -1, i64::MAX, i64::MIN, 0x1234_5678_9abc_def1] {
            assert_eq!(F80::from_i64(v).to_i64(0), Some(v));
        }
        let half = |d: f64, rc| F80::from_f64_bits(d.to_bits()).to_i64(rc);
        assert_eq!([0, 1, 2, 3].map(|rc| half(2.5, rc).unwrap()), [2, 2, 3, 2]);
        assert_eq!(
            [0, 1, 2, 3].map(|rc| half(-2.5, rc).unwrap()),
            [-2, -3, -2, -2]
        );
        assert_eq!(half(1e19, 0), None);
        assert_eq!(half(1e-300, 2), Some(1));
    }
}
