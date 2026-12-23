use crate::{coeff::ten, BigInt, BigUint, Context, Decimal as D, Small, MAX_PRECISION};
use alloc::string::{String, ToString};
use core::fmt;
use num_bigint::Sign;
use num_integer::Integer;
use num_traits::ToPrimitive;

/// Cause of a failed conversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConversionError {
    /// Value outside the destination range.
    Range,
    /// The destination cannot represent the result exactly.
    Inexact,
    /// Destination does not support this special value.
    NonFinite,
    /// Invalid literal or reserved bits.
    Invalid,
    /// Zero divisor.
    DivisionByZero,
}
impl fmt::Display for ConversionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Range => "decimal out of range",
            Self::Inexact => "inexact conversion",
            Self::NonFinite => "non-finite decimal",
            Self::Invalid => "invalid decimal encoding",
            Self::DivisionByZero => "division by zero",
        })
    }
}
impl core::error::Error for ConversionError {}
use ConversionError as E;
macro_rules! integers {
    ($($t:ty),*) => {
        $(
            impl From<$t> for D {
                fn from(n: $t) -> Self { Self::new(n as i128, 0) }
            }

            impl TryFrom<&D> for $t {
                type Error = E;
                fn try_from(x: &D) -> Result<Self, E> {
                    if !x.is_finite() { return Err(E::NonFinite); }
                    if !x.is_integer() { return Err(E::Inexact); }
                    if x.adjusted() > 38 && !x.is_zero() { return Err(E::Range); }
                    x.to_bigint()?.try_into().map_err(|_| E::Range)
                }
            }
        )*
    };
}
integers!(u8, u16, u32, u64, usize, i8, i16, i32, i64, i128, isize);
impl From<u128> for D {
    fn from(v: u128) -> Self {
        Self::raw(false, Small(v), 0)
    }
}
impl TryFrom<&D> for u128 {
    type Error = E;
    fn try_from(x: &D) -> Result<Self, E> {
        if !x.is_finite() {
            return Err(E::NonFinite);
        }
        if !x.is_integer() {
            return Err(E::Inexact);
        }
        if x.adjusted() > 38 && !x.is_zero() {
            return Err(E::Range);
        }
        x.to_bigint()?.to_u128().ok_or(E::Range)
    }
}
impl From<BigUint> for D {
    fn from(v: BigUint) -> Self {
        Self::raw(false, v.into(), 0)
    }
}
impl From<BigInt> for D {
    fn from(v: BigInt) -> Self {
        let (s, m) = v.into_parts();
        Self::raw(s == Sign::Minus, m.into(), 0)
    }
}
impl From<f32> for D {
    fn from(x: f32) -> Self {
        Self::from(f64::from(x))
    }
}
impl From<f64> for D {
    fn from(x: f64) -> Self {
        let neg = x.is_sign_negative();
        if x.is_nan() {
            return Self::NAN.with_sign(neg);
        }
        if x.is_infinite() {
            return Self::INFINITY.with_sign(neg);
        }
        if x == 0.0 {
            return Self::ZERO.with_sign(neg);
        }
        let bits = x.to_bits();
        let biased = ((bits >> 52) & 2047) as i32;
        let mut m = (bits & ((1 << 52) - 1)) | if biased != 0 { 1 << 52 } else { 0 };
        let mut e = biased.max(1) - 1075;
        let shift = m.trailing_zeros().min((-e).max(0) as u32);
        m >>= shift;
        e += shift as i32;
        if e >= 0 {
            Self::raw(neg, (BigUint::from(m) << e as usize).into(), 0)
        } else {
            Self::raw(
                neg,
                (BigUint::from(5u8).pow((-e) as u32) * m).into(),
                i64::from(e),
            )
        }
    }
}
impl D {
    /// Returns the integer part, truncating toward zero.
    pub fn to_bigint(&self) -> Result<BigInt, E> {
        if !self.is_finite() {
            return Err(E::NonFinite);
        }
        if self.is_zero() {
            return Ok(BigInt::ZERO);
        }
        if self.exp > MAX_PRECISION as i64 {
            return Err(E::Range);
        }
        let n = if self.exp < 0 {
            self.coeff.discard(-self.exp, false).0
        } else {
            self.coeff.scale(self.exp as usize)
        };
        Ok(BigInt::from_biguint(
            if self.neg { Sign::Minus } else { Sign::Plus },
            n.big(),
        ))
    }
    /// Returns a reduced exact numerator and positive denominator.
    pub fn to_ratio(&self) -> Result<(BigInt, BigUint), E> {
        if self.exp >= 0 || self.is_zero() {
            return Ok((self.to_bigint()?, 1u8.into()));
        }
        if self.scale() > MAX_PRECISION as i64 {
            return Err(E::Range);
        }
        let d = ten(self.scale() as usize);
        let n = self.coefficient();
        let g = n.gcd(&d);
        Ok((
            BigInt::from_biguint(if self.neg { Sign::Minus } else { Sign::Plus }, n / &g),
            d / g,
        ))
    }
    /// Converts to binary64 and reports exactness, including negative zero.
    pub fn to_f64(&self) -> (f64, bool) {
        if self.is_nan() {
            return (if self.neg { -f64::NAN } else { f64::NAN }, false);
        }
        let v = self.to_string().parse::<f64>().unwrap_or(f64::NAN);
        (v, Self::from(v) == *self)
    }
    /// PostgreSQL NUMERIC text adapter with the bounds used by the Go adapter.
    /// Optionally rounds excess fractional places before checking for a carry.
    pub fn postgres_text(&self, round: Option<crate::Rounding>) -> Result<String, E> {
        if self.is_nan() {
            return Ok("NaN".into());
        }
        if !self.is_finite() {
            return Err(E::NonFinite);
        }
        if self.adjusted() >= 131072 {
            return Err(E::Range);
        }
        if self.scale() > 16383 {
            let r = round.ok_or(E::Range)?;
            let z = Context::new(147456)
                .map_err(|_| E::Range)?
                .with_rounding(r)
                .quantize(self, 16383);
            if !z.is_finite() || z.adjusted() >= 131072 {
                return Err(E::Range);
            }
            return Ok(z.to_string());
        }
        Ok(self.to_string())
    }
}
impl Context {
    /// Divides two arbitrary precision integers in this context.
    pub fn from_ratio(&mut self, n: BigInt, d: BigUint) -> D {
        self.div(&n.into(), &d.into())
    }
}

/// Go database/sql decimal parts. The interface has a single NaN form
/// and does not transport diagnostic digits.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Parts {
    /// 0 for finite, 1 for infinity, 2 for NaN.
    pub form: u8,
    /// Sign bit.
    pub negative: bool,
    /// Big-endian absolute coefficient.
    pub coefficient: alloc::vec::Vec<u8>,
    /// Decimal exponent.
    pub exponent: i32,
}
impl D {
    /// Composes a value exactly from the Go database/sql representation.
    pub fn compose(parts: &Parts) -> Result<Self, E> {
        match parts.form {
            0 => Self::from_parts(
                parts.negative,
                BigUint::from_bytes_be(&parts.coefficient),
                i64::from(parts.exponent),
            ),
            1 => Ok(Self::INFINITY.with_sign(parts.negative)),
            2 => Ok(Self::NAN.with_sign(parts.negative)),
            _ => Err(E::Invalid),
        }
    }
    /// Decomposes a value for interoperability with Go database/sql.
    pub fn decompose(&self) -> Result<Parts, E> {
        let form = if self.is_nan() {
            2
        } else if self.is_infinite() {
            1
        } else {
            0
        };
        let coefficient = if self.is_finite() {
            match self.mantissa().and_then(|n| u64::try_from(n).ok()) {
                Some(n) if n != u64::MAX => n.to_be_bytes().to_vec(),
                _ => self.coefficient().to_bytes_be(),
            }
        } else {
            alloc::vec::Vec::new()
        };
        Ok(Parts {
            form,
            negative: self.neg,
            coefficient,
            exponent: self.exp.try_into().map_err(|_| E::Range)?,
        })
    }
}
