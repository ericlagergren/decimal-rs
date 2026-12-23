//! Signed 256-bit fixed point. The raw words use two's complement.

use core::{cmp::Ordering, fmt, str::FromStr};

use ruint::aliases::U256;

#[cfg(feature = "alloc")]
use crate::{BigUint, Decimal};
use crate::{
    ConversionError, Kind, Rounding,
    bounded::{Value, Wide, ten},
    literal,
};

/// A signed 256-bit coefficient multiplied by `10^(-S)`.
///
/// ```
/// use decimal::{Fixed256, Rounding};
/// let x = Fixed256::<2>::from_i128(125);
/// assert_eq!(x.checked_mul(x, Rounding::HalfEven)?.to_string(), "1.56");
/// # Ok::<(), decimal::ConversionError>(())
/// ```
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
#[repr(transparent)]
pub struct Fixed256<const S: i16>(U256);

const _: () = assert!(size_of::<Fixed256<0>>() == 32);

impl<const S: i16> Fixed256<S> {
    /// Smallest number at this scale.
    pub const MIN: Self = Self::from_raw([0, 0, 0, 1 << 63]);
    /// Largest number at this scale.
    pub const MAX: Self = Self::from_raw([u64::MAX, u64::MAX, u64::MAX, i64::MAX as u64]);
    /// Zero with the specified scale.
    pub const ZERO: Self = Self::from_i128(0);

    /// Signed decimal scale.
    pub const SCALE: i16 = S;

    /// Construct from four two's-complement words, least significant first.
    pub const fn from_raw(words: [u64; 4]) -> Self {
        Self(U256::from_limbs(words))
    }

    /// Four two's-complement words, least significant first.
    pub const fn raw(self) -> [u64; 4] {
        *self.0.as_limbs()
    }

    /// Sign-extend a scaled integer without changing the scale.
    pub const fn from_i128(coefficient: i128) -> Self {
        let high = (coefficient >> 127) as u64;
        Self::from_raw([coefficient as u64, (coefficient >> 64) as u64, high, high])
    }

    /// Sign bit of the stored coefficient.
    pub const fn is_sign_negative(self) -> bool {
        self.0.bit(255)
    }

    /// Unsigned absolute value, including the asymmetric endpoint.
    const fn magnitude(self) -> U256 {
        if self.is_sign_negative() {
            self.0.wrapping_neg()
        } else {
            self.0
        }
    }

    /// Exact input to the shared decimal kernels.
    pub(crate) fn fields(self) -> Value {
        Value::new(
            self.is_sign_negative(),
            Wide::from(self.magnitude()),
            -i64::from(S),
        )
    }

    /// Accept the negative endpoint but reject its positive counterpart.
    fn narrow(m: Wide, neg: bool) -> Result<Self, ConversionError> {
        let limit = Wide::ONE << 255usize;
        if m > limit || (m == limit && !neg) {
            return Err(ConversionError::Range);
        }
        let word = U256::from(m);
        Ok(Self(if neg { word.wrapping_neg() } else { word }))
    }

    /// Shift and round once. For FMA, add the integral term before deciding
    /// which way to round. A borrow complements the fractional remainder.
    fn finish(v: Value, add: Self, mode: Option<Rounding>) -> Result<Self, ConversionError> {
        Self::finish_at(v, add, mode, i32::from(S))
    }

    /// Shared final rounding for both signed 256-bit layouts.
    pub(super) fn finish_at(
        v: Value,
        add: Self,
        mode: Option<Rounding>,
        scale: i32,
    ) -> Result<Self, ConversionError> {
        let k = v.e + i64::from(scale);
        let (mut q, lost, half) = v.cut(-k);
        if k > 0 && !q.is_zero() {
            // Even a cancelling addend cannot remove an entire 78th digit.
            if k > 77 {
                return Err(ConversionError::Range);
            }
            q = q
                .checked_mul(ten(k as usize))
                .ok_or(ConversionError::Range)?;
        }
        let (neg, mut q, half) = Self::combine(q, v.neg, add.fields(), lost, half)?;
        if lost {
            let r = mode.ok_or(ConversionError::Inexact)?;
            if r.increment(neg, (q % Wide::from(10)).wrapping_to(), half) {
                q = q.checked_add(Wide::ONE).ok_or(ConversionError::Range)?;
            }
        }
        Self::narrow(q, neg)
    }

    /// Add an exact integer to a signed magnitude with a fractional tail.
    /// A nonzero tail survives addition, possibly complemented by a borrow.
    #[inline]
    fn combine(
        mut q: Wide,
        mut neg: bool,
        b: Value,
        lost: bool,
        mut half: Ordering,
    ) -> Result<(bool, Wide, Ordering), ConversionError> {
        if neg == b.neg {
            q = q.checked_add(b.m).ok_or(ConversionError::Range)?;
        } else if q >= b.m {
            q -= b.m;
        } else {
            neg = b.neg;
            q = b.m - q - Wide::from(lost);
            half = half.reverse();
        }
        Ok((neg, q, half))
    }

    /// Round to the destination quantum with no addend.
    pub(crate) fn fit(v: Value, mode: Option<Rounding>) -> Result<Self, ConversionError> {
        Self::finish(v, Self::default(), mode)
    }

    /// Negate the coefficient.
    ///
    /// # Errors
    ///
    /// Rejects the minimum signed integer.
    pub const fn checked_neg(self) -> Result<Self, ConversionError> {
        Self::from_i128(0).checked_sub(self)
    }

    /// Add at the stored scale.
    ///
    /// # Errors
    ///
    /// Rejects signed overflow.
    pub const fn checked_add(self, rhs: Self) -> Result<Self, ConversionError> {
        let z = Self(self.0.wrapping_add(rhs.0));
        if self.is_sign_negative() == rhs.is_sign_negative()
            && z.is_sign_negative() != self.is_sign_negative()
        {
            Err(ConversionError::Range)
        } else {
            Ok(z)
        }
    }

    /// Subtract at the stored scale.
    ///
    /// # Errors
    ///
    /// Rejects signed overflow.
    pub const fn checked_sub(self, rhs: Self) -> Result<Self, ConversionError> {
        let z = Self(self.0.wrapping_sub(rhs.0));
        if self.is_sign_negative() != rhs.is_sign_negative()
            && z.is_sign_negative() != self.is_sign_negative()
        {
            Err(ConversionError::Range)
        } else {
            Ok(z)
        }
    }

    /// Multiply and round once.
    ///
    /// # Errors
    ///
    /// Rejects a rounded result outside the signed range.
    pub fn checked_mul(self, rhs: Self, mode: Rounding) -> Result<Self, ConversionError> {
        self.checked_mul_add(rhs, Self::default(), mode)
    }

    /// Multiply and add without rounding the intermediate product.
    ///
    /// # Errors
    ///
    /// Rejects a rounded result outside the signed range.
    pub fn checked_mul_add(
        self,
        rhs: Self,
        add: Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        let a = self.fields();
        let b = rhs.fields();
        Self::finish(
            Value::new(a.neg ^ b.neg, a.m * b.m, a.e + b.e),
            add,
            Some(mode),
        )
    }

    /// Divide and round once.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor or overflow.
    pub fn checked_div(self, rhs: Self, mode: Rounding) -> Result<Self, ConversionError> {
        if rhs.0.is_zero() {
            return Err(ConversionError::DivisionByZero);
        }
        if self.0.is_zero() {
            return Ok(self);
        }
        Self::fit(
            Value::long_quotient(self.fields(), rhs.fields(), 77),
            Some(mode),
        )
    }

    /// Remainder with the sign of the dividend.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor.
    pub fn checked_rem(self, rhs: Self) -> Result<Self, ConversionError> {
        if rhs.0.is_zero() {
            return Err(ConversionError::DivisionByZero);
        }
        let m = self.magnitude() % rhs.magnitude();
        Ok(Self(if self.is_sign_negative() {
            m.wrapping_neg()
        } else {
            m
        }))
    }

    #[cfg(feature = "alloc")]
    /// Reduce an arbitrary coefficient before moving it to bounded storage.
    fn convert(x: &Decimal, mode: Option<Rounding>) -> Result<Self, ConversionError> {
        Self::convert_at(x, mode, i32::from(S))
    }

    #[cfg(feature = "alloc")]
    /// Discard low digits only after the destination scale has been chosen.
    pub(super) fn convert_at(
        x: &Decimal,
        mode: Option<Rounding>,
        scale: i32,
    ) -> Result<Self, ConversionError> {
        if !x.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if x.is_zero() {
            return Ok(Self::default());
        }
        if x.adjusted() + i64::from(scale) > 76 {
            return Err(ConversionError::Range);
        }
        // Leave one explicit guard digit for the shared rounding decision.
        let cut = (x.scale() - i64::from(scale) - 1).max(0);
        let (c, tail, _) = x.coeff.discard(cut, false);
        let m = Wide::try_from_le_slice(&c.big().to_bytes_le()).ok_or(ConversionError::Range)?;
        let mut v = Value::new(x.neg, m, x.exp + cut);
        v.tail = tail;
        Self::finish_at(v, Self::ZERO, mode, scale)
    }

    #[cfg(feature = "alloc")]
    /// Convert from an arbitrary decimal with one rounding.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values or overflow.
    pub fn round_from(x: &Decimal, mode: Rounding) -> Result<Self, ConversionError> {
        Self::convert(x, Some(mode))
    }
}

#[cfg(feature = "alloc")]
impl<const S: i16> From<Fixed256<S>> for Decimal {
    fn from(x: Fixed256<S>) -> Self {
        let m = BigUint::from_bytes_le(&x.magnitude().to_le_bytes::<32>());
        Self::raw(x.is_sign_negative(), m.into(), -i64::from(S))
    }
}

#[cfg(feature = "alloc")]
impl<const S: i16> TryFrom<&Decimal> for Fixed256<S> {
    type Error = ConversionError;
    fn try_from(x: &Decimal) -> Result<Self, ConversionError> {
        Self::convert(x, None)
    }
}

impl<const S: i16> Ord for Fixed256<S> {
    fn cmp(&self, b: &Self) -> Ordering {
        b.is_sign_negative()
            .cmp(&self.is_sign_negative())
            .then_with(|| self.0.cmp(&b.0))
    }
}

impl<const S: i16> PartialOrd for Fixed256<S> {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}

impl<const S: i16> FromStr for Fixed256<S> {
    type Err = ConversionError;
    fn from_str(s: &str) -> Result<Self, ConversionError> {
        let (kind, v) = literal::parse(s).map_err(|_| ConversionError::Invalid)?;
        if kind != Kind::Finite {
            return Err(ConversionError::NonFinite);
        }
        Self::fit(v, None)
    }
}

impl<const S: i16> fmt::Display for Fixed256<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        literal::finite(self.fields(), f, true)
    }
}

#[cfg(kani)]
mod proofs;
