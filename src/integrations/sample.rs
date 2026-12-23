//! Values for property tests and fuzzers. Uniform bits would almost never
//! produce a tie, a run of zeros or two operands of similar magnitude, so a
//! seed chooses those deliberately.

use ruint::aliases::U256;

#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128,
    Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, NumericPrecision, Scaled96,
    Scaled128, Scaled256,
    bounded::{Value, Wide, digits, ten},
};

/// Independent random choices. A smaller seed gives a simpler value and all
/// zeros give zero, which makes shrinking useful.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Seed {
    /// Ordinary numbers, extreme exponents, special values or raw bits.
    pub(super) class: u8,
    /// Shape of the coefficient.
    pub(super) pattern: u8,
    /// Coefficient length.
    pub(super) digits: u8,
    /// Sign bit.
    pub(super) neg: bool,
    /// Exponent or scale.
    pub(super) exponent: u32,
    /// Coefficient or raw bits, least significant word first.
    pub(super) words: [u64; 4],
}

impl Seed {
    /// A magnitude up to `max`, or one more for a value just out of range.
    /// Signed types can represent that as their minimum.
    fn magnitude(&self, max: Wide) -> Wide {
        let n = 1 + usize::from(self.digits) % digits(max) as usize;
        let [a, b, c, d] = self.words;
        let any = Wide::from_limbs([a, b, c, d, 0, 0, 0, 0]);
        let near = Wide::from(a % 3);
        let m = match self.pattern % 8 {
            // Any digits.
            0..=2 => any % ten(n),
            // Trailing zeros.
            3 => {
                let unit = ten(b as usize % n);
                any % ten(n) / unit * unit
            }
            // On both sides of a power of ten.
            4 => ten(n) + Wide::ONE - near,
            // On both sides of half a power of ten.
            5 => Wide::from(5) * ten(n - 1) + Wide::ONE - near,
            // Near the largest coefficient.
            6 => max + Wide::ONE - near,
            // Any bits.
            _ => any >> (usize::from(self.digits) + 256 - max.bit_len()),
        };
        m.min(max + Wide::ONE)
    }

    /// Alternate between signs, starting at zero.
    fn near_zero(&self, limit: u32) -> i64 {
        let n = i64::from(self.exponent % (2 * limit + 1));
        if n % 2 == 0 { n / 2 } else { -(n + 1) / 2 }
    }

    /// Uniform over an inclusive range.
    fn between(&self, min: i64, max: i64) -> i64 {
        min + i64::from(self.exponent) % (max - min + 1)
    }
}

/// Construct a type from a seed. Every seed is valid.
pub(super) trait Sample: Sized {
    /// Convert the seed.
    fn sample(seed: Seed) -> Self;
}

/// Cover every class of number and every cohort.
macro_rules! ieee {
    ($($t:ident),+) => {
        $(
            impl Sample for $t {
                fn sample(seed: Seed) -> Self {
                    let quantum = Self::DIGITS as i64 - 1;
                    let (min, max) = (Self::EMIN - quantum, Self::EMAX - quantum);
                    // Half of the time, use the limit itself.
                    let edge = if seed.class & 16 == 0 {
                        seed.between(0, quantum)
                    } else {
                        0
                    };
                    let exp = match seed.class % 16 {
                        0..=9 => seed.near_zero(2 * Self::DIGITS as u32),
                        10 => seed.between(min, max),
                        // Subnormal numbers and the largest exponents.
                        11 => min + edge,
                        12 => max - edge,
                        13 => {
                            let [a, ..] = seed.words;
                            let x = match a % 4 {
                                0 => Self::INFINITY,
                                1 => Self::NAN,
                                2 => Self::SNAN,
                                _ => Self::ZERO,
                            };
                            return x.with_sign(seed.neg);
                        }
                        // Redundant encodings and NaN diagnostics.
                        _ => {
                            let mut bytes = [0; size_of::<Self>()];
                            let src = U256::from_limbs(seed.words).to_le_bytes::<32>();
                            bytes.iter_mut().zip(src).for_each(|(dst, b)| *dst = b);
                            return Self::from_le_bytes(bytes);
                        }
                    };
                    let limit = ten(Self::DIGITS) - Wide::ONE;
                    let m = seed.magnitude(limit).min(limit);
                    Self::exact_finite(Value::new(seed.neg, m, exp)).unwrap_or(Self::ZERO)
                }
            }
        )+
    };
}

ieee!(
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
);

/// Cover the whole coefficient range. The exponent of a runtime scale is
/// usually small, since unrelated scales rarely interact without an error.
macro_rules! fixed {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $exp:expr $(,$expand:ident)?) => {
        impl$(<$(const $s: i16),+>)? Sample for $t$(<$($s),+>)? $(where (): NumericPrecision<$prec>)? {
            fn sample(seed: Seed) -> Self {
                let m = seed.magnitude(Self::MAX.fields()$(.$expand())?.m);
                let v = Value::new(seed.neg, m, $exp(seed));
                Self::fit(v, None).unwrap_or(if seed.neg { Self::MIN } else { Self::MAX })
            }
        }
    };
}

fixed!(Fixed32<S>, |_| -i64::from(S), wide);
fixed!(Fixed64<S>, |_| -i64::from(S), wide);
fixed!(Fixed96<S>, |_| -i64::from(S), wide);
fixed!(Fixed128<S>, |_| -i64::from(S), wide);
fixed!(Fixed256<S>, |_| -i64::from(S));
fixed!(Numeric<P, S> where P, |_| -i64::from(S));
fixed!(DotNetDecimal, |seed: Seed| -seed.between(0, 28), wide);

/// Runtime scales outside a small range are legal but rarely compatible.
macro_rules! runtime {
    ($($t:ident $(,$expand:ident)?);+) => {
        $(
            fixed!($t, |seed: Seed| {
                if seed.class % 8 == 7 {
                    seed.between(-i64::from(Self::MAX_SCALE), -i64::from(Self::MIN_SCALE))
                } else {
                    seed.near_zero(40)
                }
            } $(,$expand)?);
        )+
    };
}

runtime!(Scaled96, wide; Scaled128, wide; Scaled256; Compact64, wide);

/// Up to 77 digits. The operators are exact, so an extreme exponent would
/// mostly test the allocator. Stay close to the range of decimal128.
#[cfg(feature = "alloc")]
impl Sample for Decimal {
    fn sample(seed: Seed) -> Self {
        let m = seed.magnitude(Wide::from(U256::MAX));
        let coefficient = crate::BigUint::from_bytes_le(&m.to_le_bytes::<64>());
        let special = match seed.class % 16 {
            13 => Self::INFINITY,
            14 => Self::NAN,
            15 => Self::SNAN,
            class => {
                let exp = seed.near_zero(if class < 12 { 80 } else { 6200 });
                return Self::raw(seed.neg, coefficient.into(), exp);
            }
        };
        let coeff = if special.is_nan() {
            coefficient.into()
        } else {
            special.coeff
        };
        Self {
            neg: seed.neg,
            coeff,
            ..special
        }
    }
}

/// Apply a macro to every numeric type.
macro_rules! numeric_types {
    ($each:ident) => {
        $each!([] Bid32);
        $each!([] Bid64);
        $each!([] Bid96);
        $each!([] Bid128);
        $each!([] Bid256);
        $each!([] Dpd32);
        $each!([] Dpd64);
        $each!([] Dpd96);
        $each!([] Dpd128);
        $each!([] Dpd256);
        $each!([, const S: i16] Fixed32<S>);
        $each!([, const S: i16] Fixed64<S>);
        $each!([, const S: i16] Fixed96<S>);
        $each!([, const S: i16] Fixed128<S>);
        $each!([, const S: i16] Fixed256<S>);
        $each!([, const P: i16, const S: i16] Numeric<P, S> where P);
        $each!([] Scaled96);
        $each!([] Scaled128);
        $each!([] Scaled256);
        $each!([] Compact64);
        $each!([] DotNetDecimal);
        #[cfg(feature = "alloc")]
        $each!([] Decimal);
    };
}
pub(super) use numeric_types;
