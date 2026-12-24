//! Fixed-point decimal types.
//!
//! The const parameter `S` counts decimal places. Negative values round to
//! multiples of powers of ten, so `Fixed64<-3>` stores thousands. A signed
//! coefficient `n` represents `n × 10^(-S)`. Addition and
//! subtraction check the result at that scale. Multiplication
//! and division take an explicit [`Rounding`] mode.
//!
//! Mixed scales can round directly to a different output scale.
//!
//! ```
//! use decimal::{Fixed64, Rounding};
//! let price: Fixed64<4> = "1.2300".parse()?;
//! let units: Fixed64<3> = "1.004".parse()?;
//! let cents: Fixed64<2> = price.checked_mul_to(units, Rounding::HalfEven)?;
//! assert_eq!(cents.raw(), 123);
//! # Ok::<(), decimal::ConversionError>(())
//! ```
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

use crate::{
    ConversionError, Rounding,
    bounded::{Value, Wide, ten},
    interchange::Decoded,
    literal,
};
#[cfg(feature = "alloc")]
use crate::{Decimal, Small};

mod allocate;
pub use allocate::{AllocationWeight, EvenShares};
mod arrow;
pub use arrow::{ArrowDecimal, ByteOrder};
mod cbor;
pub use cbor::{read_cbor_decimal, write_cbor_decimal};
mod dotnet;
mod dotnet_ops;
mod mixed;
mod numeric;
mod packed;
mod parquet;
pub(crate) use numeric::BinCount;
pub use numeric::{Numeric, NumericPrecision};
pub use packed::PackedDecimal;
pub use parquet::{ParquetDecimal, ParquetStorage};
mod postgres;
mod products;
mod scaled;
mod scaled256;
mod sign;
mod wide;
#[doc(inline)]
pub use dotnet::DotNetDecimal;
pub use postgres::PostgresNumeric;
pub use scaled::{Compact64, Scaled96, Scaled128};
pub use scaled256::Scaled256;
pub(crate) use scaled256::fused_sum;
pub use wide::Fixed256;

/// The magnitude of i128::MIN cannot be cast to a positive
/// i128. Recognize it before checking the positive range.
pub(crate) const fn signed(n: u128, neg: bool) -> Result<i128, ConversionError> {
    if neg && n == 1 << 127 {
        return Ok(i128::MIN);
    }
    if n > i128::MAX as u128 {
        return Err(ConversionError::Range);
    }
    let v = n as i128;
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

#[cfg(feature = "alloc")]
/// Convert the magnitude to a scaled integer, optionally allowing rounding.
fn rescale(x: &Decimal, scale: i32, r: Option<Rounding>) -> Result<u128, ConversionError> {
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

/// Compute (a·b + c·d)/d with a single rounding when an intermediate
/// overflows i128. Each product has magnitude at most 2^254, so even
/// their sum fits in U256. Only narrow after allowing cancellation.
fn wide_fma(a: i128, b: i128, c: i128, d: u128, mode: Rounding) -> Result<i128, ConversionError> {
    use ruint::aliases::U256;

    let product = U256::from(a.unsigned_abs()) * U256::from(b.unsigned_abs());
    let add = U256::from(c.unsigned_abs()) * U256::from(d);
    let neg = (a < 0) ^ (b < 0);
    let (sum, neg) = if neg == (c < 0) {
        (product + add, neg)
    } else if product >= add {
        (product - add, neg)
    } else {
        (add - product, !neg)
    };
    let (q, rem) = sum.div_rem(U256::from(d));
    let q = u128::try_from(q).map_err(|_| ConversionError::Range)?;
    let m = crate::midpoint::round_parts(q, rem.wrapping_to(), d, neg, mode)
        .ok_or(ConversionError::Range)?;
    signed(m, neg)
}

/// Signed 32-bit integer in units of 10^(-S).
#[repr(transparent)]
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct Fixed32<const S: i16>(i32);

/// Signed 64-bit integer in units of 10^(-S).
#[repr(transparent)]
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct Fixed64<const S: i16>(i64);

/// A signed 96-bit integer in units of `10^(-S)`.
///
/// The coefficient ranges from `-2^95` through `2^95 - 1`.
/// Storage uses three 32-bit words, least significant first.
/// [`Self::raw`] sign-extends the value to an `i128`.
#[repr(transparent)]
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct Fixed96<const S: i16>(pub(crate) [u32; 3]);

/// Signed 128-bit integer in units of 10^(-S).
#[repr(transparent)]
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq, Hash)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct Fixed128<const S: i16>(i128);
const _: () = {
    assert!(size_of::<Fixed32<0>>() == 4);
    assert!(size_of::<Fixed64<0>>() == 8);
    assert!(size_of::<Fixed96<0>>() == 12);
    assert!(size_of::<Fixed128<0>>() == 16);
};

impl<const S: i16> Fixed32<S> {
    /// Smallest number at this scale.
    pub const MIN: Self = Self(i32::MIN);
    /// Largest number at this scale.
    pub const MAX: Self = Self(i32::MAX);
    /// Zero with the specified scale.
    pub const ZERO: Self = Self(0);

    /// Constructs from a scaled integer, without rounding.
    pub const fn from_raw(x: i32) -> Self {
        Self(x)
    }

    /// Scaled signed coefficient.
    pub const fn raw(self) -> i32 {
        self.0
    }

    /// Check the coefficient against the signed 32-bit range.
    pub(crate) const fn narrow(v: i128) -> Result<Self, ConversionError> {
        if v < i32::MIN as i128 || v > i32::MAX as i128 {
            Err(ConversionError::Range)
        } else {
            Ok(Self(v as i32))
        }
    }
}

impl<const S: i16> Fixed64<S> {
    /// Smallest number at this scale.
    pub const MIN: Self = Self(i64::MIN);
    /// Largest number at this scale.
    pub const MAX: Self = Self(i64::MAX);
    /// Zero with the specified scale.
    pub const ZERO: Self = Self(0);

    /// Constructs from a scaled integer, without rounding.
    pub const fn from_raw(x: i64) -> Self {
        Self(x)
    }

    /// Scaled signed coefficient.
    pub const fn raw(self) -> i64 {
        self.0
    }

    /// Check the coefficient against the signed 64-bit range.
    pub(crate) const fn narrow(v: i128) -> Result<Self, ConversionError> {
        if v < i64::MIN as i128 || v > i64::MAX as i128 {
            Err(ConversionError::Range)
        } else {
            Ok(Self(v as i64))
        }
    }
}

impl<const S: i16> Fixed96<S> {
    /// Smallest number at this scale.
    pub const MIN: Self = Self([0, 0, 1 << 31]);
    /// Largest number at this scale.
    pub const MAX: Self = Self([u32::MAX, u32::MAX, i32::MAX as u32]);
    /// Zero with the specified scale.
    pub const ZERO: Self = Self([0; 3]);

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
    pub(crate) const fn narrow(v: i128) -> Result<Self, ConversionError> {
        Self::from_raw(v)
    }
}

impl<const S: i16> Fixed128<S> {
    /// Smallest number at this scale.
    pub const MIN: Self = Self(i128::MIN);
    /// Largest number at this scale.
    pub const MAX: Self = Self(i128::MAX);
    /// Zero with the specified scale.
    pub const ZERO: Self = Self(0);

    /// Constructs from a scaled integer, without rounding.
    pub const fn from_raw(x: i128) -> Self {
        Self(x)
    }

    /// Scaled signed coefficient.
    pub const fn raw(self) -> i128 {
        self.0
    }

    /// Keep an already full-width signed coefficient unchanged.
    pub(crate) const fn narrow(v: i128) -> Result<Self, ConversionError> {
        Ok(Self(v))
    }
}

/// Define the arithmetic common to signed fixed scales.
macro_rules! fixed {
    ($name:ident, $tiny:literal, $overflow:literal) => {
        impl<const S: i16> $name<S> {
            /// Signed decimal scale. Negative scales count places left of the point.
            pub const SCALE: i16 = S;

            /// Expand the signed coefficient and its compile-time quantum.
            pub(crate) const fn fields(self) -> Decoded {
                let n = self.raw() as i128;
                Decoded::finite(n < 0, n.unsigned_abs(), -(S as i64))
            }

            /// Expand without rescaling, including the signed minimum.
            const fn mixed_term(self) -> Value {
                self.fields().wide()
            }

            /// Narrow a bounded result directly to the destination scale.
            pub(crate) const fn fit(
                v: Value,
                r: Option<Rounding>,
            ) -> Result<Self, ConversionError> {
                let n = match v.scaled(S as i32, r) {
                    Ok(n) => n,
                    Err(e) => return Err(e),
                };
                match signed(n, v.neg) {
                    Ok(v) => Self::narrow(v),
                    Err(e) => Err(e),
                }
            }

            /// At scale S the raw answer is sqrt(raw * 10^S). Once
            /// the radicand is integral there is no midpoint tie:
            /// (q + 1/2)^2 = q^2 + q + 1/4. A rounded u128 root is
            /// at most 2^64, so the cast to i128 is exact.
            #[inline]
            pub(crate) const fn rounded_root(
                m: u128,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                let q = if m <= u32::MAX as u128 {
                    (m as u32).isqrt() as u128
                } else if m <= u64::MAX as u128 {
                    (m as u64).isqrt() as u128
                } else {
                    m.isqrt()
                };
                let rem = m - q * q;
                let side = if rem > q {
                    Ordering::Greater
                } else {
                    Ordering::Less
                };
                let inc = rem != 0 && mode.increment(false, (q % 10) as u8, side);
                Self::narrow(q as i128 + inc as i128)
            }

            #[cfg(feature = "alloc")]
            /// Converts, rounding to the requested scale.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs and coefficients that exceed the
            /// signed range after rounding.
            pub fn round_from(x: &Decimal, mode: Rounding) -> Result<Self, ConversionError> {
                Self::narrow(signed(rescale(x, i32::from(S), Some(mode))?, x.neg)?)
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

            /// Align both terms at scale 2S and round the final sum once.
            #[inline]
            pub(crate) fn scaled_fma(
                self,
                b: Self,
                c: Self,
                d: i128,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                let a = i128::from(self.raw());
                let b = i128::from(b.raw());
                let c = i128::from(c.raw());
                if let Some(sum) = a
                    .checked_mul(b)
                    .and_then(|p| p.checked_add(c.checked_mul(d)?))
                {
                    let neg = sum < 0;
                    let m = quick(sum.unsigned_abs(), d as u128, neg, mode)?;
                    return Self::narrow(signed(m, neg)?);
                }
                Self::narrow(wide_fma(a, b, c, d as u128, mode)?)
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
            /// Wide products stay in fixed-size storage.
            ///
            /// # Errors
            ///
            /// Returns [`ConversionError::Range`] if the rounded
            /// coefficient cannot be represented.
            pub fn checked_mul(self, rhs: Self, r: Rounding) -> Result<Self, ConversionError> {
                self.checked_mul_to(rhs, r)
            }

            /// Multiply at full width, rounding once to the requested scale.
            ///
            /// # Errors
            ///
            /// Rejects overflow of the rounded output coefficient.
            #[inline]
            pub fn checked_mul_to<const B: i16, const OUT: i16>(
                self,
                rhs: $name<B>,
                r: Rounding,
            ) -> Result<$name<OUT>, ConversionError> {
                // The exact product has scale S + B. Widen before either
                // operation since all three scales can independently be MIN.
                let cut = i32::from(S) + i32::from(B) - i32::from(OUT);
                let (a, b) = (i128::from(self.raw()), i128::from(rhs.raw()));
                if cut == 0 {
                    return $name::<OUT>::narrow(a.checked_mul(b).ok_or(ConversionError::Range)?);
                }
                let neg = (a < 0) ^ (b < 0);
                // For a signed w-bit coefficient, |a*b| <= 2^(2w-2).
                // At this scale every nonzero product lies below half a unit.
                if cut >= $tiny {
                    let up = a != 0 && b != 0 && r.increment(neg, 0, Ordering::Less);
                    return $name::<OUT>::narrow(if neg {
                        -i128::from(up)
                    } else {
                        i128::from(up)
                    });
                }
                if cut < 0 {
                    // Restoring a negative scale only appends zeros. Every
                    // nonzero intermediate must fit the signed result.
                    if a == 0 || b == 0 {
                        return $name::<OUT>::narrow(0);
                    }
                    // Even one unit expands past the magnitude of MIN.
                    if cut <= -$overflow {
                        return Err(ConversionError::Range);
                    }
                    let m = 10i128
                        .checked_pow(cut.unsigned_abs())
                        .and_then(|k| a.checked_mul(b)?.checked_mul(k))
                        .ok_or(ConversionError::Range)?;
                    return $name::<OUT>::narrow(m);
                }
                // Discard exactly cut places, retaining the full remainder.
                if let (Some(m), Some(d)) = (
                    a.unsigned_abs().checked_mul(b.unsigned_abs()),
                    10u128.checked_pow(cut as u32),
                ) {
                    return $name::<OUT>::narrow(signed(quick(m, d, neg, r)?, neg)?);
                }
                $name::<OUT>::fit(Value::product(self.fields(), rhs.fields()), Some(r))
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
                if S < 0 {
                    if b == 0 {
                        return Err(ConversionError::DivisionByZero);
                    }
                    if a == 0 {
                        return Self::narrow(0);
                    }
                    // Scale the divisor instead of generating and then
                    // discarding a full-precision fractional quotient.
                    let d = 10u128
                        .checked_pow(u32::from(S.unsigned_abs()))
                        .and_then(|k| b.unsigned_abs().checked_mul(k));
                    let m = match d {
                        Some(d) => quick(a.unsigned_abs(), d, neg, r)?,
                        // An overflowing divisor is strictly above 2^128
                        // (it has a factor of five), while |a| <= 2^127.
                        None => u128::from(r.increment(neg, 0, Ordering::Less)),
                    };
                    return Self::narrow(signed(m, neg)?);
                }
                // The input scales cancel. Shift the numerator
                // before dividing so the quotient has scale S.
                if let Some(m) = 10u128
                    .checked_pow(S as u32)
                    .and_then(|u| a.unsigned_abs().checked_mul(u))
                {
                    return Self::narrow(signed(quick(m, b.unsigned_abs(), neg, r)?, neg)?);
                }
                if b == 0 {
                    return Err(ConversionError::DivisionByZero);
                }
                if a == 0 {
                    return Self::narrow(0);
                }
                // Even 1 / 2^127 scaled by 10^77 exceeds i128::MAX.
                // Below that bound, the entire numerator fits in 383 bits.
                if S >= 77 {
                    return Err(ConversionError::Range);
                }
                let d = b.unsigned_abs();
                let m = Wide::from(a.unsigned_abs()) * ten(S as usize);
                let (q, rem) = m.div_rem(Wide::from(d));
                let q = u128::try_from(q).map_err(|_| ConversionError::Range)?;
                let z = crate::midpoint::round_parts(q, rem.wrapping_to(), d, neg, r)
                    .ok_or(ConversionError::Range)?;
                Self::narrow(signed(z, neg)?)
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

        #[cfg(feature = "alloc")]
        impl<const S: i16> From<$name<S>> for Decimal {
            fn from(x: $name<S>) -> Self {
                Decimal::new(i128::from(x.raw()), i32::from(S))
            }
        }

        #[cfg(feature = "alloc")]
        impl<const S: i16> TryFrom<&Decimal> for $name<S> {
            type Error = ConversionError;

            fn try_from(x: &Decimal) -> Result<Self, ConversionError> {
                Self::narrow(signed(rescale(x, i32::from(S), None)?, x.neg)?)
            }
        }

        impl<const S: i16> FromStr for $name<S> {
            type Err = ConversionError;

            fn from_str(s: &str) -> Result<Self, ConversionError> {
                Self::parse_exact(s)
            }
        }

        impl<const S: i16> fmt::Display for $name<S> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                literal::display(self.fields(), f, true)
            }
        }

        impl<const S: i16> PartialOrd for $name<S> {
            fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
                Some(self.cmp(b))
            }
        }

        impl<const S: i16> Ord for $name<S> {
            fn cmp(&self, b: &Self) -> Ordering {
                self.raw().cmp(&b.raw())
            }
        }
    };
}

// First scales with 10^tiny > 2^(2w-1) and 10^overflow > 2^(w-1).
fixed!(Fixed32, 19, 10);
fixed!(Fixed64, 39, 19);
fixed!(Fixed96, 58, 29);
fixed!(Fixed128, 77, 39);
