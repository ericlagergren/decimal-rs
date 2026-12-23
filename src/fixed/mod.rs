//! Fixed-point decimal types.
//!
//! The const parameter `S` counts decimal places. A signed
//! coefficient `n` represents `n × 10^(-S)`. Addition and
//! subtraction check the result at that scale. Multiplication
//! and division take an explicit [`Rounding`] mode.
//!
//! [`DotNetDecimal`] stores its scale alongside the coefficient.
//! Its 96 magnitude bits are distinct from the signed 96-bit
//! representation of [`Fixed96`].
//!
//! # Examples
//!
//! ```
//! use decimal::{ConversionError, Fixed64, Rounding};
//!
//! type Cents = Fixed64<2>;
//!
//! let amount = Cents::from_raw(125);
//! let two = Cents::from_raw(200);
//! assert_eq!(amount.checked_div(two, Rounding::HalfEven)?.raw(), 62);
//! assert_eq!(amount.checked_div(two, Rounding::HalfUp)?.raw(), 63);
//! assert_eq!("1.001".parse::<Cents>(), Err(ConversionError::Inexact));
//! # Ok::<(), ConversionError>(())
//! ```

use core::{cmp::Ordering, fmt, str::FromStr};

use crate::{Coeff, ConversionError, Decimal, Rounding, Small};

mod dotnet;

#[doc(inline)]
pub use dotnet::DotNetDecimal;

/// The magnitude of i128::MIN cannot be cast to a positive
/// i128. Recognize it before checking the positive range.
pub(crate) fn signed(n: u128, neg: bool) -> Result<i128, ConversionError> {
    if neg && n == 1 << 127 {
        return Ok(i128::MIN);
    }
    let v = i128::try_from(n).map_err(|_| ConversionError::Range)?;
    Ok(if neg { -v } else { v })
}

/// Divide compact magnitudes and report zero divisors or rounding overflow.
#[inline]
fn quick(a: u128, b: u128, neg: bool, mode: Rounding) -> Result<u128, ConversionError> {
    if b == 0 {
        return Err(ConversionError::DivisionByZero);
    }
    crate::midpoint::rounded_div(a, b, neg, mode).ok_or(ConversionError::Range)
}

/// Round a ratio of wide coefficients to an unsigned 128-bit magnitude.
fn rounded(a: Coeff, b: Coeff, neg: bool, mode: Rounding) -> Result<u128, ConversionError> {
    if b == Small(0) {
        return Err(ConversionError::DivisionByZero);
    }
    let (q, r) = a.div_rem(&b);
    let Small(q) = q else {
        return Err(ConversionError::Range);
    };
    let inc = r != Small(0) && mode.increment(neg, (q % 10) as u8, r.cmp(&b.sub(&r)));
    q.checked_add(u128::from(inc)).ok_or(ConversionError::Range)
}

/// Convert the magnitude to a scaled integer, optionally allowing rounding.
fn rescale(x: &Decimal, scale: u8, r: Option<Rounding>) -> Result<u128, ConversionError> {
    if !x.is_finite() {
        return Err(ConversionError::NonFinite);
    }
    if x.is_zero() {
        return Ok(0);
    }
    let n = x.scale() - i64::from(scale);
    if x.adjusted() + i64::from(scale) > 38 {
        return Err(ConversionError::Range);
    }
    if n <= 0 {
        return match x.coeff.scale((-n) as usize) {
            Small(v) => Ok(v),
            _ => Err(ConversionError::Range),
        };
    }
    let (q, lost, half) = x.coeff.discard(n, false);
    let Small(q) = q else {
        return Err(ConversionError::Range);
    };
    if !lost {
        return Ok(q);
    }
    let inc = r
        .ok_or(ConversionError::Inexact)?
        .increment(x.neg, (q % 10) as u8, half);
    q.checked_add(u128::from(inc)).ok_or(ConversionError::Range)
}

/// Signed 64-bit integer in units of 10^(-S).
#[repr(transparent)]
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash)]
pub struct Fixed64<const S: u8>(i64);

/// A signed 96-bit integer in units of `10^(-S)`.
///
/// The coefficient ranges from `-2^95` through `2^95 - 1`.
/// Storage uses three 32-bit words, least significant first.
/// [`Self::raw`] sign-extends the value to an `i128`.
#[repr(transparent)]
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash)]
pub struct Fixed96<const S: u8>([u32; 3]);

/// Signed 128-bit integer in units of 10^(-S).
#[repr(transparent)]
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash)]
pub struct Fixed128<const S: u8>(i128);
const _: () = {
    assert!(size_of::<Fixed64<0>>() == 8);
    assert!(size_of::<Fixed96<0>>() == 12);
    assert!(size_of::<Fixed128<0>>() == 16);
};

impl<const S: u8> Fixed64<S> {
    /// Constructs from a scaled integer, without rounding.
    pub const fn from_raw(x: i64) -> Self {
        Self(x)
    }

    /// Scaled signed coefficient.
    pub const fn raw(self) -> i64 {
        self.0
    }

    /// Check the coefficient against the signed 64-bit range.
    const fn narrow(v: i128) -> Result<Self, ConversionError> {
        if v < i64::MIN as i128 || v > i64::MAX as i128 {
            Err(ConversionError::Range)
        } else {
            Ok(Self(v as i64))
        }
    }
}

impl<const S: u8> Fixed96<S> {
    /// Constructs from a scaled integer, checking the signed 96-bit range.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] outside the signed 96-bit range.
    pub const fn from_raw(x: i128) -> Result<Self, ConversionError> {
        if x < -(1 << 95) || x >= 1 << 95 {
            return Err(ConversionError::Range);
        }
        // Store the least significant word first. The range
        // check guarantees that the discarded high bits are
        // copies of the sign bit.
        Ok(Self([x as u32, (x >> 32) as u32, (x >> 64) as u32]))
    }

    /// Sign-extended scaled coefficient.
    pub const fn raw(self) -> i128 {
        // Sign-extend the high word before shifting. The two
        // low words must be zero-extended.
        self.0[0] as i128 | (self.0[1] as i128) << 32 | ((self.0[2] as i32) as i128) << 64
    }

    /// Share the signed 96-bit check with raw construction.
    const fn narrow(v: i128) -> Result<Self, ConversionError> {
        Self::from_raw(v)
    }
}

impl<const S: u8> Fixed128<S> {
    /// Constructs from a scaled integer, without rounding.
    pub const fn from_raw(x: i128) -> Self {
        Self(x)
    }

    /// Scaled signed coefficient.
    pub const fn raw(self) -> i128 {
        self.0
    }

    /// Keep an already full-width signed coefficient unchanged.
    const fn narrow(v: i128) -> Result<Self, ConversionError> {
        Ok(Self(v))
    }
}

/// Define the arithmetic common to all three fixed scales.
macro_rules! fixed {
    ($name:ident) => {
        impl<const S: u8> $name<S> {
            /// Number of places after the decimal point.
            pub const SCALE: u8 = S;

            /// Converts, rounding to the requested scale.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs and coefficients that exceed the
            /// signed range after rounding.
            pub fn round_from(x: &Decimal, mode: Rounding) -> Result<Self, ConversionError> {
                Self::narrow(signed(rescale(x, S, Some(mode))?, x.neg)?)
            }

            /// Reverses the sign, checking the asymmetric signed range.
            ///
            /// # Errors
            ///
            /// Returns [`ConversionError::Range`] for the most negative coefficient.
            pub const fn checked_neg(self) -> Result<Self, ConversionError> {
                match (self.raw() as i128).checked_neg() {
                    Some(n) => Self::narrow(n),
                    None => Err(ConversionError::Range),
                }
            }

            /// Exact checked addition.
            ///
            /// # Errors
            ///
            /// Returns [`ConversionError::Range`] if the sum exceeds the
            /// signed range.
            pub const fn checked_add(self, rhs: Self) -> Result<Self, ConversionError> {
                match (self.raw() as i128).checked_add(rhs.raw() as i128) {
                    Some(n) => Self::narrow(n),
                    None => Err(ConversionError::Range),
                }
            }

            /// Exact checked subtraction.
            ///
            /// # Errors
            ///
            /// Returns [`ConversionError::Range`] if the difference exceeds
            /// the signed range.
            pub const fn checked_sub(self, rhs: Self) -> Result<Self, ConversionError> {
                match (self.raw() as i128).checked_sub(rhs.raw() as i128) {
                    Some(n) => Self::narrow(n),
                    None => Err(ConversionError::Range),
                }
            }

            /// Multiplies and rounds the product back to scale `S`.
            ///
            /// An intermediate that exceeds 128 bits may allocate.
            ///
            /// # Errors
            ///
            /// Returns [`ConversionError::Range`] if the rounded
            /// coefficient cannot be represented.
            pub fn checked_mul(self, rhs: Self, r: Rounding) -> Result<Self, ConversionError> {
                let (a, b) = (i128::from(self.raw()), i128::from(rhs.raw()));
                let neg = (a < 0) ^ (b < 0);
                // The product has scale 2S. Divide by 10^S to
                // restore scale S, keeping the full remainder.
                if let (Some(m), Some(d)) = (
                    a.unsigned_abs().checked_mul(b.unsigned_abs()),
                    10u128.checked_pow(u32::from(S)),
                ) {
                    return Self::narrow(signed(quick(m, d, neg, r)?, neg)?);
                }
                let product = Small(a.unsigned_abs()).mul(&Small(b.unsigned_abs()));
                Self::narrow(signed(
                    rounded(product, Small(1).scale(S as usize), neg, r)?,
                    neg,
                )?)
            }

            /// Divides two values of the same scale and rounds once.
            ///
            /// # Errors
            ///
            /// Returns [`ConversionError::DivisionByZero`] for a zero
            /// divisor or [`ConversionError::Range`] if the rounded
            /// coefficient cannot be represented.
            pub fn checked_div(self, rhs: Self, r: Rounding) -> Result<Self, ConversionError> {
                let (a, b) = (i128::from(self.raw()), i128::from(rhs.raw()));
                let neg = (a < 0) ^ (b < 0);
                // The input scales cancel. Shift the numerator
                // before dividing so the quotient has scale S.
                if let Some(m) = 10u128
                    .checked_pow(u32::from(S))
                    .and_then(|u| a.unsigned_abs().checked_mul(u))
                {
                    return Self::narrow(signed(quick(m, b.unsigned_abs(), neg, r)?, neg)?);
                }
                let q = rounded(
                    Small(a.unsigned_abs()).scale(S as usize),
                    Small(b.unsigned_abs()),
                    neg,
                    r,
                )?;
                Self::narrow(signed(q, neg)?)
            }

            /// Exact remainder with the sign of the dividend.
            ///
            /// # Errors
            ///
            /// Returns [`ConversionError::DivisionByZero`] for a zero
            /// divisor.
            pub const fn checked_rem(self, rhs: Self) -> Result<Self, ConversionError> {
                let b = rhs.raw() as i128;
                if b == 0 {
                    return Err(ConversionError::DivisionByZero);
                }
                // MIN % -1 is zero even though MIN / -1 would
                // overflow. The zero divisor was checked above.
                Self::narrow((self.raw() as i128).wrapping_rem(b))
            }
        }

        impl<const S: u8> From<$name<S>> for Decimal {
            fn from(x: $name<S>) -> Self {
                Decimal::new(i128::from(x.raw()), i32::from(S))
            }
        }

        impl<const S: u8> TryFrom<&Decimal> for $name<S> {
            type Error = ConversionError;

            fn try_from(x: &Decimal) -> Result<Self, ConversionError> {
                Self::narrow(signed(rescale(x, S, None)?, x.neg)?)
            }
        }

        impl<const S: u8> FromStr for $name<S> {
            type Err = ConversionError;

            fn from_str(s: &str) -> Result<Self, ConversionError> {
                Self::try_from(&s.parse::<Decimal>().map_err(|_| ConversionError::Invalid)?)
            }
        }

        impl<const S: u8> fmt::Display for $name<S> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                Decimal::from(*self).format_fixed(f)
            }
        }

        impl<const S: u8> PartialOrd for $name<S> {
            fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
                Some(self.cmp(b))
            }
        }

        impl<const S: u8> Ord for $name<S> {
            fn cmp(&self, b: &Self) -> Ordering {
                self.raw().cmp(&b.raw())
            }
        }
    };
}

fixed!(Fixed64);
fixed!(Fixed96);
fixed!(Fixed128);
