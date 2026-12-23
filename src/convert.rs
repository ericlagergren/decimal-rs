//! Exact conversions and database representations.

use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use core::fmt;

use num_bigint::Sign;
use num_integer::Integer;
use num_traits::ToPrimitive;

use crate::{BigInt, BigUint, Context, Decimal, MAX_PRECISION, Small, coeff::ten};

/// Cause of a failed conversion.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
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

/// Implement primitive integer conversions that reject fractional inputs.
macro_rules! integers {
    ($($t:ty),*) => {
        $(
            impl From<$t> for Decimal {
                fn from(n: $t) -> Self {
                    Self::new(n as i128, 0)
                }
            }

            impl TryFrom<&Decimal> for $t {
                type Error = ConversionError;

                fn try_from(x: &Decimal) -> Result<Self, ConversionError> {
                    if !x.is_finite() {
                        return Err(ConversionError::NonFinite);
                    }
                    if !x.is_integer() {
                        return Err(ConversionError::Inexact);
                    }
                    if x.adjusted() > 38 && !x.is_zero() {
                        return Err(ConversionError::Range);
                    }
                    x.to_bigint()?.try_into().map_err(|_| ConversionError::Range)
                }
            }
        )*
    };
}

integers!(u8, u16, u32, u64, usize, i8, i16, i32, i64, i128, isize);
impl From<u128> for Decimal {
    fn from(v: u128) -> Self {
        Self::raw(false, Small(v), 0)
    }
}

impl TryFrom<&Decimal> for u128 {
    type Error = ConversionError;

    fn try_from(x: &Decimal) -> Result<Self, ConversionError> {
        if !x.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if !x.is_integer() {
            return Err(ConversionError::Inexact);
        }
        if x.adjusted() > 38 && !x.is_zero() {
            return Err(ConversionError::Range);
        }
        x.to_bigint()?.to_u128().ok_or(ConversionError::Range)
    }
}

impl From<BigUint> for Decimal {
    fn from(v: BigUint) -> Self {
        Self::raw(false, v.into(), 0)
    }
}

impl From<BigInt> for Decimal {
    fn from(v: BigInt) -> Self {
        let (s, m) = v.into_parts();
        Self::raw(s == Sign::Minus, m.into(), 0)
    }
}

impl From<f32> for Decimal {
    fn from(x: f32) -> Self {
        Self::from(f64::from(x))
    }
}

/// Converts the exact binary value into a decimal.
///
/// The binary approximation of `0.1` has a nonzero tail. To
/// represent one tenth exactly, parse the decimal literal.
///
/// ```
/// use decimal::Decimal;
///
/// let literal: Decimal = "0.1".parse()?;
/// let binary = Decimal::from(0.1_f64);
/// assert_ne!(literal, binary);
/// assert_eq!(binary.to_f64(), (0.1, true));
/// # Ok::<(), decimal::ParseError>(())
/// ```
impl From<f64> for Decimal {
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
        // Write the finite value as m × 2^e. Cancel powers of
        // two before expanding 2^(-k) as 5^k × 10^(-k). This
        // gives the shortest exact coefficient for e < 0.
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

impl Decimal {
    /// Returns the integer part, truncating toward zero.
    ///
    /// Use `TryFrom<&Decimal>` on a primitive integer type to
    /// reject fractional inputs instead.
    ///
    /// # Errors
    ///
    /// Special values return [`ConversionError::NonFinite`].
    /// An exponent above [`MAX_PRECISION`] requires too much
    /// expansion and returns [`ConversionError::Range`].
    pub fn to_bigint(&self) -> Result<BigInt, ConversionError> {
        if !self.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if self.is_zero() {
            return Ok(BigInt::ZERO);
        }
        if self.exp > MAX_PRECISION as i64 {
            return Err(ConversionError::Range);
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
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::NonFinite`] for special values or
    /// [`ConversionError::Range`] if the required power of ten exceeds the
    /// expansion limit.
    pub fn to_ratio(&self) -> Result<(BigInt, BigUint), ConversionError> {
        if self.exp >= 0 || self.is_zero() {
            return Ok((self.to_bigint()?, 1u8.into()));
        }
        if self.scale() > MAX_PRECISION as i64 {
            return Err(ConversionError::Range);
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
    ///
    /// # Errors
    ///
    /// Rejects infinities and values outside the PostgreSQL digit bounds.
    /// Excess fractional digits require a rounding mode.
    pub fn postgres_text(&self, round: Option<crate::Rounding>) -> Result<String, ConversionError> {
        if self.is_nan() {
            return Ok("NaN".into());
        }
        if !self.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if self.adjusted() >= 131072 {
            return Err(ConversionError::Range);
        }
        if self.scale() > 16383 {
            let r = round.ok_or(ConversionError::Range)?;
            let z = Context::new(147456)
                .map_err(|_| ConversionError::Range)?
                .with_rounding(r)
                .quantize(self, 16383);
            if !z.is_finite() || z.adjusted() >= 131072 {
                return Err(ConversionError::Range);
            }
            return Ok(z.to_string());
        }
        Ok(self.to_string())
    }
}

impl Context {
    /// Divides two arbitrary precision integers in this context.
    pub fn from_ratio(&mut self, n: BigInt, d: BigUint) -> Decimal {
        self.div(&Decimal::from(n), &Decimal::from(d))
    }
}

/// Go database/sql decimal parts. The interface has a single NaN form
/// and does not transport diagnostic digits.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Parts {
    /// 0 for finite, 1 for infinity, 2 for NaN.
    pub form: u8,
    /// Sign bit.
    pub negative: bool,
    /// Big-endian absolute coefficient.
    pub coefficient: Vec<u8>,
    /// Decimal exponent.
    pub exponent: i32,
}

impl Decimal {
    /// Composes a value exactly from the Go database/sql representation.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Invalid`] for an unknown form.
    pub fn compose(parts: &Parts) -> Result<Self, ConversionError> {
        match parts.form {
            0 => Self::from_parts(
                parts.negative,
                BigUint::from_bytes_be(&parts.coefficient),
                i64::from(parts.exponent),
            ),
            1 => Ok(Self::INFINITY.with_sign(parts.negative)),
            2 => Ok(Self::NAN.with_sign(parts.negative)),
            _ => Err(ConversionError::Invalid),
        }
    }

    /// Decomposes a value for interoperability with Go database/sql.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the exponent does not fit an
    /// `i32`.
    pub fn decompose(&self) -> Result<Parts, ConversionError> {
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
            Vec::new()
        };
        Ok(Parts {
            form,
            negative: self.neg,
            coefficient,
            exponent: self.exp.try_into().map_err(|_| ConversionError::Range)?,
        })
    }
}
