//! Signed 256-bit fixed point. The raw words use two's complement.

use core::{cmp::Ordering, fmt, str::FromStr};

use ruint::aliases::U256;

use super::kernel::{self, Shift};
#[cfg(feature = "alloc")]
use crate::{BigUint, Decimal};
use crate::{
    ConversionError, Rounding,
    bounded::{Value, Wide, digits, greater, last_digit, scale_256},
    limbs::{self, Term},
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
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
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
    pub(super) const fn magnitude(self) -> U256 {
        if self.is_sign_negative() {
            self.0.wrapping_neg()
        } else {
            self.0
        }
    }

    /// Exact input to the shared decimal kernels.
    pub(crate) const fn fields(self) -> Value {
        let [a, b, c, d] = self.magnitude().into_limbs();
        Value::new(
            self.is_sign_negative(),
            Wide::from_limbs([a, b, c, d, 0, 0, 0, 0]),
            -(S as i64),
        )
    }

    /// Accept the negative endpoint but reject its positive counterpart.
    pub(crate) const fn narrow(m: Wide, neg: bool) -> Result<Self, ConversionError> {
        let [a, b, c, d, e, f, g, h] = m.into_limbs();
        if e | f | g | h != 0 || (d >= 1 << 63 && !(neg && d == 1 << 63 && a | b | c == 0)) {
            return Err(ConversionError::Range);
        }
        let word = U256::from_limbs([a, b, c, d]);
        Ok(Self(if neg { word.wrapping_neg() } else { word }))
    }

    /// Shift and round once. For FMA, add the integral term before deciding
    /// which way to round. A borrow complements the fractional remainder.
    const fn finish(v: Value, add: Self, mode: Option<Rounding>) -> Result<Self, ConversionError> {
        Self::finish_at(v, add, mode, S as i32)
    }

    /// Shared final rounding for both signed 256-bit layouts.
    pub(super) const fn finish_at(
        v: Value,
        add: Self,
        mode: Option<Rounding>,
        scale: i32,
    ) -> Result<Self, ConversionError> {
        let k = v.e + scale as i64;
        let (mut q, lost, half) = v.cut(-k);
        if k > 0 && q.bit_len() != 0 {
            // Two 256-bit magnitudes cannot cancel a 79-digit term.
            if k > 77 || digits(q) + k > 78 {
                return Err(ConversionError::Range);
            }
            q = scale_256(q, k as u32);
        }
        let (neg, mut q, half) = match Self::combine(q, v.neg, add.fields(), lost, half) {
            Ok(parts) => parts,
            Err(e) => return Err(e),
        };
        if lost {
            let Some(r) = mode else {
                return Err(ConversionError::Inexact);
            };
            if r.increment(neg, last_digit(q), half) {
                let Some(next) = q.checked_add(Wide::ONE) else {
                    return Err(ConversionError::Range);
                };
                q = next;
            }
        }
        Self::narrow(q, neg)
    }

    /// Add an exact integer to a signed magnitude with a fractional tail.
    /// A nonzero tail survives addition, possibly complemented by a borrow.
    #[inline]
    const fn combine(
        mut q: Wide,
        mut neg: bool,
        b: Value,
        lost: bool,
        mut half: Ordering,
    ) -> Result<(bool, Wide, Ordering), ConversionError> {
        if neg == b.neg {
            let Some(sum) = q.checked_add(b.m) else {
                return Err(ConversionError::Range);
            };
            q = sum;
        } else if !greater(b.m, q) {
            q = q.wrapping_sub(b.m);
        } else {
            neg = b.neg;
            q = b.m.wrapping_sub(q);
            if lost {
                q = q.wrapping_sub(Wide::ONE);
            }
            half = half.reverse();
        }
        Ok((neg, q, half))
    }

    /// Round to the destination quantum with no addend.
    pub(crate) const fn fit(v: Value, mode: Option<Rounding>) -> Result<Self, ConversionError> {
        if let [a, b, c, d, 0, 0, 0, 0] = v.m.into_limbs()
            && !v.tail
        {
            let places = (-(S as i64)).saturating_sub(v.e);
            let m = kernel::rescaled(v.neg, [a, b, c, d], places, mode);
            return Self::close(m, v.neg);
        }
        if let Some(mode) = mode {
            let places = (-(S as i64)).saturating_sub(v.e);
            if let Some((m, _)) = kernel::narrowed_value(&v, places, mode) {
                return Self::close(Ok(m), v.neg);
            }
        }
        Self::finish(v, Self::ZERO, mode)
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

    /// Check a rounded magnitude against the signed range.
    #[cfg_attr(not(debug_assertions), inline(always))]
    const fn close(
        m: Result<[u64; 4], ConversionError>,
        neg: bool,
    ) -> Result<Self, ConversionError> {
        let m = match m {
            Ok(m) => U256::from_limbs(m),
            Err(e) => return Err(e),
        };
        let z = Self(if neg { m.wrapping_neg() } else { m });
        // Only zero lacks the sign that its magnitude was given.
        if z.is_sign_negative() == neg || m.bit_len() == 0 {
            Ok(z)
        } else {
            Err(ConversionError::Range)
        }
    }

    /// Sign and magnitude.
    const fn wide_limbs(self) -> (bool, [u64; 4]) {
        (self.is_sign_negative(), self.magnitude().into_limbs())
    }

    /// Add another product, or subtract it, before rounding once. None if the
    /// general code has to decide the result.
    pub(crate) const fn fitted_products(
        self,
        b: Self,
        c: Self,
        d: Self,
        sub: bool,
        mode: Rounding,
    ) -> Option<Self> {
        let shift = const { &Shift::<4>::new(S as i32) };
        let ((n, a), (m, b)) = (self.wide_limbs(), b.wide_limbs());
        let p = (n != m, limbs::mul(a, b));
        let ((n, a), (m, b)) = (c.wide_limbs(), d.wide_limbs());
        let q = ((n != m) != sub, limbs::mul(a, b));
        match kernel::summed(p, q, shift, mode) {
            Some((neg, m)) => match Self::close(m, neg) {
                Ok(z) => Some(z),
                Err(_) => None,
            },
            None => None,
        }
    }

    /// Sign, magnitude and exponent.
    pub(crate) const fn limb_term(self) -> Term<4> {
        let m = self.magnitude().into_limbs();
        (self.is_sign_negative(), m, -(S as i64))
    }

    /// Store an exact number, unless it does not fit.
    pub(crate) const fn from_limb_term((neg, m, e): Term<4>) -> Option<Self> {
        let m = kernel::rescaled(neg, m, -(S as i64) - e, None);
        match Self::close(m, neg) {
            Ok(z) => Some(z),
            Err(_) => None,
        }
    }

    /// Round to a multiple of 10^places units, for a positive number of
    /// places.
    pub(crate) const fn coarsened(
        self,
        places: i64,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        let (neg, a) = (self.is_sign_negative(), self.magnitude().into_limbs());
        Self::close(kernel::coarsened(neg, a, places, mode), neg)
    }

    /// Move to another scale at compile time.
    pub(super) const fn moved<const OUT: i16>(
        self,
        mode: Option<Rounding>,
    ) -> Result<Fixed256<OUT>, ConversionError> {
        let (neg, a) = (self.is_sign_negative(), self.magnitude().into_limbs());
        let places = S as i64 - OUT as i64;
        Fixed256::close(kernel::rescaled(neg, a, places, mode), neg)
    }

    /// Drop places of the coefficient, or append them if negative.
    pub(crate) const fn shifted(
        self,
        places: i64,
        mode: Option<Rounding>,
    ) -> Result<Self, ConversionError> {
        let (neg, a) = (self.is_sign_negative(), self.magnitude().into_limbs());
        Self::close(kernel::rescaled(neg, a, places, mode), neg)
    }

    /// At scale S the coefficient of the root is sqrt(raw × 10^S).
    pub(crate) const fn rounded_root(self, mode: Rounding) -> Result<Self, ConversionError> {
        if self.is_sign_negative() {
            return Err(ConversionError::NonFinite);
        }
        let a = self.0.into_limbs();
        if self.0.bit_len() == 0 {
            return Ok(self);
        }
        let shift = const { &Shift::new(-(S as i32)) };
        match kernel::root(a, shift, mode) {
            Some(m) => Self::close(m, false),
            None => Self::fit(self.fields().sqrt(77), Some(mode)),
        }
    }

    /// Multiply and round once.
    ///
    /// # Errors
    ///
    /// Rejects a rounded result outside the signed range.
    #[inline]
    pub const fn checked_mul(self, rhs: Self, mode: Rounding) -> Result<Self, ConversionError> {
        self.checked_mul_to(rhs, mode)
    }

    /// Multiply at full width, then round directly to the output scale.
    ///
    /// # Errors
    ///
    /// Rejects overflow of the final coefficient.
    #[inline]
    pub const fn checked_mul_to<const B: i16, const OUT: i16>(
        self,
        rhs: Fixed256<B>,
        mode: Rounding,
    ) -> Result<Fixed256<OUT>, ConversionError> {
        let neg = self.is_sign_negative() ^ rhs.is_sign_negative();
        let (a, b) = (self.magnitude().into_limbs(), rhs.magnitude().into_limbs());
        let places = S as i32 + B as i32 - OUT as i32;
        let shift = const { &Shift::new(S as i32 + B as i32 - OUT as i32) };
        Fixed256::close(kernel::product(neg, a, b, places, shift, mode), neg)
    }

    /// Multiply and add without rounding the intermediate product.
    ///
    /// # Errors
    ///
    /// Rejects a rounded result outside the signed range.
    pub const fn checked_mul_add(
        self,
        rhs: Self,
        add: Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        let neg = self.is_sign_negative() ^ rhs.is_sign_negative();
        let (a, b) = (self.magnitude().into_limbs(), rhs.magnitude().into_limbs());
        let c = (add.is_sign_negative(), add.magnitude().into_limbs());
        let shift = const { &Shift::new(S as i32) };
        if let Some((neg, m)) = kernel::fused((neg, a, b), c, shift, mode) {
            return Self::close(m, neg);
        }
        let p = super::products::product(self.fields(), rhs.fields());
        Self::finish(p, add, Some(mode))
    }

    /// Divide and round once.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor or overflow.
    #[inline]
    pub const fn checked_div(self, rhs: Self, mode: Rounding) -> Result<Self, ConversionError> {
        self.checked_div_to(rhs, mode)
    }

    /// Divide and round once to the output scale.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor and overflow of the final coefficient.
    #[inline]
    pub const fn checked_div_to<const B: i16, const OUT: i16>(
        self,
        rhs: Fixed256<B>,
        mode: Rounding,
    ) -> Result<Fixed256<OUT>, ConversionError> {
        let neg = self.is_sign_negative() ^ rhs.is_sign_negative();
        let (a, b) = (self.magnitude().into_limbs(), rhs.magnitude().into_limbs());
        let places = S as i32 - B as i32 - OUT as i32;
        let shift = const { &Shift::new(S as i32 - B as i32 - OUT as i32) };
        Fixed256::close(kernel::quotient(neg, a, b, places, shift, mode), neg)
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
            .then_with(|| {
                // For equal signs, unsigned order is signed order. Use the
                // portable borrow so Kani can check this same implementation.
                let (diff, borrow) = self.0.overflowing_sub(b.0);
                if borrow {
                    Ordering::Less
                } else if diff.is_zero() {
                    Ordering::Equal
                } else {
                    Ordering::Greater
                }
            })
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
        Self::parse_exact(s)
    }
}

impl<const S: i16> fmt::Display for Fixed256<S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        literal::finite(self.fields(), f, true)
    }
}

#[cfg(kani)]
mod proofs;
