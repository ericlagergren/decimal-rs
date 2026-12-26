//! Identities, bounds, signs and primitive conversions. Most `num-traits`
//! operations require infallible `Add` and `Mul`. The scale of a fixed-point
//! type can even rule out one, so those types only have bounds and
//! conversions.

#[cfg(feature = "alloc")]
use alloc::string::ToString;
use core::fmt::Write;

use ::num_traits::{
    Bounded, ConstOne, ConstZero, FromPrimitive, MulAdd, Num, One, Signed, ToPrimitive, Zero,
};

#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DecimalClassify, DecimalConvert, DotNetDecimal,
    Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Kind,
    Numeric, NumericPrecision, ParseError, Rounding, Scaled96, Scaled128, Scaled256,
    bounded::Value, interchange::Decoded,
};

/// Supply identities for generic floating-point algorithms.
macro_rules! floating {
    ($t:ty) => {
        impl Zero for $t {
            fn zero() -> Self {
                Self::ZERO
            }

            fn is_zero(&self) -> bool {
                DecimalClassify::is_zero(self)
            }
        }

        impl One for $t {
            fn one() -> Self {
                Self::ONE
            }
        }

        impl ConstZero for $t {
            const ZERO: Self = Self::ZERO;
        }

        impl ConstOne for $t {
            const ONE: Self = Self::ONE;
        }

        impl Num for $t {
            type FromStrRadixErr = ParseError;

            /// Only decimal literals are supported.
            fn from_str_radix(s: &str, radix: u32) -> Result<Self, ParseError> {
                if radix == 10 {
                    s.parse()
                } else {
                    Err(ParseError)
                }
            }
        }

        /// Signs behave as for `f64`, so both zeros and NaNs have one.
        impl Signed for $t {
            fn abs(&self) -> Self {
                self.clone().with_sign(false)
            }

            fn abs_sub(&self, other: &Self) -> Self {
                if self <= other {
                    Self::ZERO
                } else {
                    self - other
                }
            }

            fn signum(&self) -> Self {
                if self.is_nan() {
                    self.clone()
                } else {
                    Self::ONE.with_sign(self.is_sign_negative())
                }
            }

            fn is_positive(&self) -> bool {
                !self.is_sign_negative()
            }

            fn is_negative(&self) -> bool {
                self.is_sign_negative()
            }
        }
    };
}

/// Word formats also have finite bounds.
macro_rules! ieee {
    ($t:ty) => {
        floating!($t);
        impl MulAdd for $t {
            type Output = Self;
            fn mul_add(self, b: Self, c: Self) -> Self {
                self.mul_add(b, c)
            }
        }

        impl Bounded for $t {
            fn min_value() -> Self {
                Self::MIN
            }

            fn max_value() -> Self {
                Self::MAX
            }
        }
    };
}

ieee!(Bid32);
ieee!(Bid64);
ieee!(Bid96);
ieee!(Bid128);
ieee!(Bid256);
ieee!(Dpd32);
ieee!(Dpd64);
ieee!(Dpd96);
ieee!(Dpd128);
ieee!(Dpd256);

#[cfg(feature = "alloc")]
floating!(Decimal);

#[cfg(feature = "alloc")]
impl MulAdd for Decimal {
    type Output = Self;
    fn mul_add(self, b: Self, c: Self) -> Self {
        let mut ctx = crate::Context::UNLIMITED;
        ctx.fma(&self, &b, &c)
    }
}

/// All finite formats have a largest positive and negative value.
macro_rules! bounds {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?) => {
        impl$(<$(const $s: i16),+>)? Bounded for $t$(<$($s),+>)? $(where (): NumericPrecision<$prec>)? {
            fn min_value() -> Self {
                Self::MIN
            }

            fn max_value() -> Self {
                Self::MAX
            }
        }
    };
}

bounds!(Fixed32<S>);
bounds!(Fixed64<S>);
bounds!(Fixed96<S>);
bounds!(Fixed128<S>);
bounds!(Fixed256<S>);
bounds!(Numeric<P,S> where P);
bounds!(Scaled96);
bounds!(Scaled128);
bounds!(Compact64);
bounds!(Scaled256);
bounds!(DotNetDecimal);

/// Text on the stack. The longest exact `f64` expansion is that of the
/// smallest subnormal, with a sign, "0." and 1074 digits.
struct Text {
    /// ASCII digits and punctuation.
    bytes: [u8; 1100],
    /// Initialized prefix.
    len: usize,
}

impl Text {
    /// An empty buffer.
    const EMPTY: Self = Self {
        bytes: [0; 1100],
        len: 0,
    };

    /// The text written so far.
    fn as_str(&self) -> Option<&str> {
        core::str::from_utf8(self.bytes.get(..self.len)?).ok()
    }
}

impl Write for Text {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let end = self.len + s.len();
        self.bytes
            .get_mut(self.len..end)
            .ok_or(core::fmt::Error)?
            .copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

/// Expand a finite binary value to all of its decimal digits, so that the
/// parser rounds once.
fn expand(x: f64) -> Option<Text> {
    let bits = x.to_bits();
    let biased = (bits >> 52 & 0x7ff) as usize;
    let fraction = bits & ((1 << 52) - 1);
    let m = fraction | if biased == 0 { 0 } else { 1 << 52 };
    let places = if m == 0 {
        0
    } else {
        (1075 - biased.max(1) as i64 - i64::from(m.trailing_zeros())).max(0) as usize
    };
    let mut text = Text::EMPTY;
    write!(text, "{x:.places$}").ok()?;
    Some(text)
}

/// Discard any fraction, as `as` does for `f64`.
fn truncate(kind: Kind, v: Value) -> Option<(bool, u128)> {
    if kind != Kind::Finite {
        return None;
    }
    let m = v.scaled(0, Some(Rounding::Down)).ok()?;
    Some((v.neg && m != 0, m))
}

/// Round once to a binary format, which the standard parser does correctly.
fn binary<T: core::str::FromStr>(kind: Kind, v: Value) -> Option<T> {
    let mut text = Text::EMPTY;
    text.write_str(if v.neg { "-" } else { "" }).ok()?;
    match kind {
        Kind::Finite => write!(text, "{}e{}", v.m, v.e),
        Kind::Infinite => text.write_str("inf"),
        _ => text.write_str("nan"),
    }
    .ok()?;
    text.as_str()?.parse().ok()
}

/// Read both parts of a decoded number.
const fn decoded(x: Decoded) -> (Kind, Value) {
    (x.kind, x.wide())
}

/// Conversions out of a type never fail for a finite value that fits.
macro_rules! to_primitive {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $parts:expr) => {
        impl$(<$(const $s: i16),+>)? ToPrimitive for $t$(<$($s),+>)? $(where (): NumericPrecision<$prec>)? {
            fn to_i64(&self) -> Option<i64> {
                self.to_i128()?.try_into().ok()
            }

            fn to_u64(&self) -> Option<u64> {
                self.to_u128()?.try_into().ok()
            }

            fn to_i128(&self) -> Option<i128> {
                let (kind, v) = $parts(self.fields());
                let (neg, m) = truncate(kind, v)?;
                crate::fixed::signed(m, neg).ok()
            }

            fn to_u128(&self) -> Option<u128> {
                let (kind, v) = $parts(self.fields());
                let (neg, m) = truncate(kind, v)?;
                (!neg).then_some(m)
            }

            fn to_f32(&self) -> Option<f32> {
                let (kind, v) = $parts(self.fields());
                binary(kind, v)
            }

            fn to_f64(&self) -> Option<f64> {
                let (kind, v) = $parts(self.fields());
                binary(kind, v)
            }
        }
    };
}

/// Round like `f32`, including integers beyond the precision.
macro_rules! ieee_primitive {
    ($t:ident, $parts:expr) => {
        to_primitive!($t, $parts);

        impl FromPrimitive for $t {
            fn from_i64(n: i64) -> Option<Self> {
                Self::from_i128(n.into())
            }

            fn from_u64(n: u64) -> Option<Self> {
                Self::from_i128(n.into())
            }

            fn from_i128(n: i128) -> Option<Self> {
                Self::try_from_rounded(&Scaled128::new(n, 0), Rounding::HalfEven).ok()
            }

            fn from_u128(n: u128) -> Option<Self> {
                let n = Scaled256::new([n as u64, (n >> 64) as u64, 0, 0], 0);
                Self::try_from_rounded(&n, Rounding::HalfEven).ok()
            }

            fn from_f32(x: f32) -> Option<Self> {
                Self::from_f64(x.into())
            }

            fn from_f64(x: f64) -> Option<Self> {
                if x.is_nan() {
                    return Some(Self::NAN.with_sign(x.is_sign_negative()));
                }
                if x.is_infinite() {
                    return Some(Self::INFINITY.with_sign(x.is_sign_negative()));
                }
                let text = expand(x)?;
                let (value, _) = Self::parse_round(text.as_str()?, Rounding::HalfEven).ok()?;
                Some(value)
            }
        }
    };
}

/// Integers have to be exact. Binary fractions round to the scale, because
/// hardly any of them would be.
macro_rules! fixed_primitive {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $parts:expr) => {
        to_primitive!($t$(<$($s),+>)? $(where $prec)?, $parts);

        impl$(<$(const $s: i16),+>)? FromPrimitive for $t$(<$($s),+>)? $(where (): NumericPrecision<$prec>)? {
            fn from_i64(n: i64) -> Option<Self> {
                n.try_into().ok()
            }

            fn from_u64(n: u64) -> Option<Self> {
                n.try_into().ok()
            }

            fn from_i128(n: i128) -> Option<Self> {
                n.try_into().ok()
            }

            fn from_u128(n: u128) -> Option<Self> {
                n.try_into().ok()
            }

            fn from_f32(x: f32) -> Option<Self> {
                Self::from_f64(x.into())
            }

            fn from_f64(x: f64) -> Option<Self> {
                if !x.is_finite() {
                    return None;
                }
                Self::parse_round(expand(x)?.as_str()?, Rounding::HalfEven).ok()
            }
        }
    };
}

ieee_primitive!(Bid32, decoded);
ieee_primitive!(Bid64, decoded);
ieee_primitive!(Bid96, decoded);
ieee_primitive!(Bid128, decoded);
ieee_primitive!(Bid256, |x: crate::interchange::Fields| (x.kind, x.wide()));
ieee_primitive!(Dpd32, decoded);
ieee_primitive!(Dpd64, decoded);
ieee_primitive!(Dpd96, decoded);
ieee_primitive!(Dpd128, decoded);
ieee_primitive!(Dpd256, |x: crate::interchange::Fields| (x.kind, x.wide()));
fixed_primitive!(Fixed32<S>, decoded);
fixed_primitive!(Fixed64<S>, decoded);
fixed_primitive!(Fixed96<S>, decoded);
fixed_primitive!(Fixed128<S>, decoded);
fixed_primitive!(Fixed256<S>, |v| (Kind::Finite, v));
fixed_primitive!(Numeric<P, S> where P, |v| (Kind::Finite, v));
fixed_primitive!(Scaled96, decoded);
fixed_primitive!(Scaled128, decoded);
fixed_primitive!(Scaled256, |v| (Kind::Finite, v));
fixed_primitive!(Compact64, decoded);
fixed_primitive!(DotNetDecimal, decoded);

#[cfg(feature = "alloc")]
impl ToPrimitive for Decimal {
    fn to_i64(&self) -> Option<i64> {
        self.to_i128()?.try_into().ok()
    }

    fn to_u64(&self) -> Option<u64> {
        self.to_u128()?.try_into().ok()
    }

    fn to_i128(&self) -> Option<i128> {
        self.integer_part()?.to_i128()
    }

    fn to_u128(&self) -> Option<u128> {
        self.integer_part()?.to_u128()
    }

    fn to_f32(&self) -> Option<f32> {
        if self.is_nan() {
            return Some(f32::NAN.copysign(if self.neg { -1.0 } else { 1.0 }));
        }
        self.to_string().parse().ok()
    }

    /// The inherent method of the same name also reports exactness.
    fn to_f64(&self) -> Option<f64> {
        Some(Self::to_f64(self).0)
    }
}

#[cfg(feature = "alloc")]
impl Decimal {
    /// Bound the expansion before discarding the fraction.
    fn integer_part(&self) -> Option<crate::BigInt> {
        if !self.is_finite() || !self.is_zero() && self.adjusted() > 38 {
            return None;
        }
        self.to_bigint().ok()
    }
}

/// Every conversion is exact.
#[cfg(feature = "alloc")]
impl FromPrimitive for Decimal {
    fn from_i64(n: i64) -> Option<Self> {
        Some(n.into())
    }

    fn from_u64(n: u64) -> Option<Self> {
        Some(n.into())
    }

    fn from_i128(n: i128) -> Option<Self> {
        Some(n.into())
    }

    fn from_u128(n: u128) -> Option<Self> {
        Some(n.into())
    }

    fn from_f32(x: f32) -> Option<Self> {
        Some(x.into())
    }

    fn from_f64(x: f64) -> Option<Self> {
        Some(x.into())
    }
}
