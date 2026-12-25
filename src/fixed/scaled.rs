//! Signed coefficients with a runtime decimal scale.

use core::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    str::FromStr,
};

use super::{
    Fixed96, fit,
    kernel::{join, limbs as magnitude, ratio_limbs, rescaled, wide},
    signed,
};
#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{
    ConversionError, Rounding,
    bounded::{Value, Wide, ten},
    interchange::Decoded,
    limbs::{self, Term},
    literal,
};

/// A signed 96-bit coefficient and a signed 32-bit decimal scale.
///
/// The value is `coefficient × 10^(-scale)`. Equality, ordering and hashing
/// ignore redundant zeros. Addition and subtraction are exact. Multiplication
/// and division take a rounding mode, with exact alternatives available.
///
/// ```
/// use decimal::{Scaled96, Rounding};
/// let a: Scaled96 = "1.20".parse()?;
/// let b = Scaled96::new(3, 0)?;
/// assert_eq!(a.checked_div_to(b, 2, Rounding::HalfEven)?.to_string(), "0.40");
/// # Ok::<(), decimal::ConversionError>(())
/// ```
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct Scaled96 {
    /// The scale is stored separately, so use a scale-zero integer here.
    pub(crate) coefficient: Fixed96<0>,
    /// Decimal places, including negative scales.
    pub(crate) scale: i32,
}

const _: () = assert!(size_of::<Scaled96>() == 16);

impl Scaled96 {
    /// Decode the stored scale.
    const fn stored_scale(self) -> i32 {
        self.scale
    }

    /// Most negative representable value.
    pub const MIN: Self = Self {
        coefficient: Fixed96::MIN,
        scale: i32::MIN,
    };
    /// Largest representable value.
    pub const MAX: Self = Self {
        coefficient: Fixed96::MAX,
        scale: i32::MIN,
    };
    /// Zero at scale zero.
    pub const ZERO: Self = Self {
        coefficient: Fixed96::ZERO,
        scale: 0,
    };

    /// Constructs a value with the specified scale.
    ///
    /// # Errors
    ///
    /// Rejects coefficients outside the signed 96-bit range.
    pub const fn new(coefficient: i128, scale: i32) -> Result<Self, ConversionError> {
        match Fixed96::from_raw(coefficient) {
            Ok(coefficient) => Ok(Self { coefficient, scale }),
            Err(e) => Err(e),
        }
    }

    /// Construct from a coefficient in range.
    const fn pack(coefficient: i128, scale: i32) -> Self {
        let m = coefficient as u128;
        Self {
            coefficient: Fixed96([m as u32, (m >> 32) as u32, (m >> 64) as u32]),
            scale,
        }
    }

    /// The sign-extended coefficient without rescaling.
    pub const fn coefficient(self) -> i128 {
        self.coefficient.raw()
    }
}

/// Clamp the preferred scale before trying the coefficient range.
pub(super) const fn clamp_scale(s: i64, min: i32, max: i32) -> i32 {
    if s < min as i64 {
        min
    } else if s > max as i64 {
        max
    } else {
        s as i32
    }
}

/// Largest candidate scale preserving the input quantum and digit budget.
/// The signed binary boundary may require one more digit to be removed.
pub(super) const fn candidate(
    preferred: i64,
    adjusted: i64,
    digits: i64,
    min: i32,
    max: i32,
) -> Result<i32, ConversionError> {
    let scale = clamp_scale(preferred, min, max) as i64;
    let bound = digits - 1 - adjusted;
    if bound < min as i64 {
        Err(ConversionError::Range)
    } else if bound < scale {
        Ok(bound as i32)
    } else {
        Ok(scale as i32)
    }
}

/// Take a remainder at the finer scale without constructing a huge power of ten.
pub(super) fn remainder(a: Value, b: Value) -> Result<Value, ConversionError> {
    if b.m.is_zero() {
        return Err(ConversionError::DivisionByZero);
    }
    let m = a.m;
    let d = b.m;
    let shift = a.e - b.e;
    let rem = if shift > 0 {
        m.mul_mod(Wide::from(10).pow_mod(Wide::from(shift as u64), d), d)
    } else if shift < -76 {
        return Ok(a);
    } else {
        m % (d * ten((-shift) as usize))
    };
    Ok(Value::new(a.neg, rem, a.e.min(b.e)))
}

/// Preserve the preferred scale of exact quotients, with guard digits
/// for the largest coefficient when the expansion does not terminate.
const fn quotient(a: Decoded, b: Decoded) -> Result<Value, ConversionError> {
    if b.coeff == 0 {
        Err(ConversionError::DivisionByZero)
    } else if a.coeff == 0 {
        Ok(Value::new(false, Wide::ZERO, a.exp - b.exp))
    } else {
        Ok(Value::quotient(a, b, 39))
    }
}

/// Scale selection, exact sums and parsing are identical for all widths.
macro_rules! runtime {
    ($name:ident, $digits:literal, $scale:ty, $n:literal, $bits:literal $(, $mixed:ident)?) => {
        impl fit::Format<$n> for $name {
            const BITS: u32 = $bits;
            const SCALES: (i64, i64) = (<$scale>::MIN as i64, <$scale>::MAX as i64);
        }

        impl $name {
            /// Divide unless the general code has to decide the result.
            pub(super) const fn fitted_quotient(self, b: Self, mode: Option<Rounding>) -> Option<Self> {
                let ((n, x, s), (m, y, t)) = (self.parts(), b.parts());
                if limbs::is_zero(&x) || limbs::is_zero(&y) {
                    return None;
                }
                Self::fitted(n != m, fit::quotient::<Self, $n>(n != m, x, y, s - t, mode))
            }

            /// Take a remainder unless the scales are too far apart.
            pub(super) const fn fitted_remainder(self, b: Self) -> Option<Self> {
                let ((neg, x, s), (_, y, t)) = (self.parts(), b.parts());
                if limbs::is_zero(&y) {
                    return None;
                }
                Self::fitted(neg, fit::remainder((x, s), (y, t)))
            }

            /// Root at the finest scale that fits, unless exact.
            pub(crate) const fn rounded_root(
                self,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                let (neg, a, _) = self.parts();
                if !limbs::is_zero(&a) {
                    if neg {
                        return Err(ConversionError::NonFinite);
                    }
                    if let Some(z) = self.fitted_root(mode) {
                        return Ok(z);
                    }
                }
                Self::fit(self.term().sqrt(77), Some(mode))
            }

            /// Take the root of a positive number unless the general code has
            /// to decide the result.
            pub(super) const fn fitted_root(self, mode: Rounding) -> Option<Self> {
                let (_, a, s) = self.parts();
                Self::fitted(false, fit::root::<Self, $n>(a, s, mode))
            }

            /// Sign, magnitude and exponent.
            pub(crate) const fn limb_term(self) -> Term<$n> {
                let (neg, m, scale) = self.parts();
                (neg, m, -scale)
            }

            /// Store an exact number at a supported scale, unless the
            /// coefficient does not fit.
            pub(crate) const fn from_limb_term((neg, m, e): Term<$n>) -> Option<Self> {
                match Self::narrow_limbs(wide((m, [0; $n])), neg, -e as i32) {
                    Ok(z) => Some(z),
                    Err(_) => None,
                }
            }

            /// Move the coefficient to another scale.
            const fn shifted(
                self,
                scale: i32,
                mode: Option<Rounding>,
            ) -> Result<Self, ConversionError> {
                let (neg, a, s) = self.parts();
                match rescaled(neg, a, s - scale as i64, mode) {
                    Ok(m) => Self::narrow_limbs(wide((m, [0; $n])), neg, scale),
                    Err(e) => Err(e),
                }
            }

            /// Fuse multiplication and addition unless the general code has
            /// to decide the result.
            pub(super) const fn fitted_fma(self, b: Self, c: Self, mode: Rounding) -> Option<Self> {
                let ((n, x, s), (m, y, t)) = (self.parts(), b.parts());
                let p = (n != m, limbs::mul(x, y), s + t);
                let (n, m, s) = c.parts();
                match fit::fused::<Self, $n>(p, (n, (m, [0; $n]), s), Some(mode)) {
                    Some((neg, m, scale)) => Self::fitted(neg, Some((m, scale))),
                    None => None,
                }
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
                let ((n, x, s), (m, y, t)) = (self.parts(), b.parts());
                let p = (n != m, limbs::mul(x, y), s + t);
                let ((n, x, s), (m, y, t)) = (c.parts(), d.parts());
                let q = ((n != m) != sub, limbs::mul(x, y), s + t);
                match fit::fused::<Self, $n>(p, q, Some(mode)) {
                    Some((neg, m, scale)) => Self::fitted(neg, Some((m, scale))),
                    None => None,
                }
            }

            /// Minimum supported decimal scale.
            pub const MIN_SCALE: i32 = <$scale>::MIN as i32;
            /// Maximum supported decimal scale.
            pub const MAX_SCALE: i32 = <$scale>::MAX as i32;

            /// Reduce scale only as far as required by the signed range.
            pub(crate) const fn fit(
                v: Value,
                r: Option<Rounding>,
            ) -> Result<Self, ConversionError> {
                if let Some(z) = Self::fitted(v.neg, fit::unchanged::<Self, $n>(v)) {
                    return Ok(z);
                }
                if v.exact_zero() {
                    return Self::zero_at($crate::fixed::scaled::clamp_scale(
                        -v.e,
                        Self::MIN_SCALE,
                        Self::MAX_SCALE,
                    ));
                }
                if let Some(z) = Self::fitted(v.neg, fit::fit_value::<Self, $n>(&v, r)) {
                    return Ok(z);
                }
                let s = match candidate(
                    -v.e,
                    v.adjusted(),
                    $digits,
                    Self::MIN_SCALE,
                    Self::MAX_SCALE,
                ) {
                    Ok(s) => s,
                    Err(e) => return Err(e),
                };
                match Self::at(v, s, r) {
                    Err(ConversionError::Range) if s > Self::MIN_SCALE => Self::at(v, s - 1, r),
                    result => result,
                }
            }

            /// Divide with a preferred quantum and explicit rounding.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor or overflow.
            pub const fn const_div(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
                if let Some(z) = self.fitted_quotient(b, Some(mode)) {
                    return Ok(z);
                }
                match self.const_quotient(b) {
                    Ok(q) => Self::fit(q, Some(mode)),
                    Err(e) => Err(e),
                }
            }

            /// Evaluate an exact quotient in a constant expression.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor, overflow or inexact division.
            pub const fn const_div_exact(self, b: Self) -> Result<Self, ConversionError> {
                if let Some(z) = self.fitted_quotient(b, None) {
                    return Ok(z);
                }
                match self.const_quotient(b) {
                    Ok(q) => Self::fit(q, None),
                    Err(e) => Err(e),
                }
            }

            /// Divide directly at the requested scale.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor or overflow.
            pub const fn const_div_to(
                self,
                b: Self,
                scale: i32,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                let ((n, x, s), (m, y, t)) = (self.parts(), b.parts());
                if limbs::is_zero(&y) {
                    return Err(ConversionError::DivisionByZero);
                }
                if limbs::is_zero(&x) {
                    return Self::zero_at(scale);
                }
                let neg = n != m;
                // No more than 10^154 fits eight limbs.
                let places = clamp_scale(scale as i64 - (s - t), -1000, 1000);
                let (x, y) = (wide((x, [0; $n])), wide((y, [0; $n])));
                match ratio_limbs(neg, x, y, places, Some(mode)) {
                    Ok(q) => Self::narrow_limbs(q, neg, scale),
                    Err(e) => Err(e),
                }
            }

            /// Exact signed remainder at the finer input scale.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor.
            pub const fn const_rem(self, b: Self) -> Result<Self, ConversionError> {
                if let Some(z) = self.fitted_remainder(b) {
                    return Ok(z);
                }
                match $crate::traits::integer::truncating(self.term(), b.term()).1 {
                    Ok(r) => Self::fit(r, None),
                    Err(e) => Err(e),
                }
            }

            /// Change scale with one rounding step.
            ///
            /// # Errors
            ///
            /// Returns a range error if the new coefficient does not fit.
            pub const fn rescale(
                self,
                scale: i32,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                self.shifted(scale, Some(mode))
            }

            /// Change scale without rounding.
            ///
            /// # Errors
            ///
            /// Rejects overflow or discarded nonzero digits.
            pub const fn rescale_exact(self, scale: i32) -> Result<Self, ConversionError> {
                self.shifted(scale, None)
            }

            /// Keep the preferred quantum on a successful native operation.
            /// Overflow may still be exact after removing trailing zeros.
            #[inline]
            const fn sum(self, rhs: Self, subtract: bool) -> Result<Self, ConversionError> {
                if let Some(z) = self.direct_sum(rhs, subtract) {
                    return Ok(z);
                }
                self.wide_sum(rhs, subtract)
            }

            /// Align once, then fit the exact signed result.
            #[inline(never)]
            const fn wide_sum(self, rhs: Self, subtract: bool) -> Result<Self, ConversionError> {
                $(
                    if self.scale() != rhs.scale()
                        && let Some(z) = self.$mixed(rhs, subtract)
                    {
                        return Ok(z);
                    }
                )?
                let mut b = rhs.term();
                b.neg ^= subtract;
                Self::fit(self.term().sum(b, false), None)
            }

            /// Add at the finer scale, removing only redundant zeros if necessary.
            ///
            /// # Errors
            ///
            /// Rejects an unrepresentable exact sum.
            #[inline]
            pub const fn checked_add(self, rhs: Self) -> Result<Self, ConversionError> {
                self.sum(rhs, false)
            }

            /// Subtract exactly, including a minimum coefficient on the right.
            ///
            /// # Errors
            ///
            /// Rejects an unrepresentable exact difference.
            #[inline]
            pub const fn checked_sub(self, rhs: Self) -> Result<Self, ConversionError> {
                self.sum(rhs, true)
            }
        }

        impl FromStr for $name {
            type Err = ConversionError;
            fn from_str(s: &str) -> Result<Self, ConversionError> {
                Self::parse_exact(s)
            }
        }
    };
}
pub(super) use runtime;

/// Multiply by a positive power of ten without narrowing a scale gap.
/// A nonzero i128 cannot expand by 39 digits, even at the negative endpoint.
#[inline]
#[expect(
    clippy::indexing_slicing,
    reason = "gaps through 38 index the 39 powers"
)]
const fn expand(m: i128, gap: u32) -> Option<i128> {
    if m == 0 {
        return Some(0);
    }
    if gap > 38 {
        return None;
    }
    m.checked_mul(crate::bounded::compact::POW10[gap as usize] as i128)
}

/// Multiply without the overflow check that single words do not need.
#[inline]
const fn multiply(x: i128, y: i128) -> Option<i128> {
    let (a, b) = (x as i64, y as i64);
    if a as i128 == x && b as i128 == y {
        return Some(a as i128 * b as i128);
    }
    x.checked_mul(y)
}

/// Align at the finer scale. abs_diff handles even MIN versus MAX.
#[inline]
const fn aligned(x: i128, sx: i32, y: i128, sy: i32) -> Option<(i128, i128, i32)> {
    if sx == sy {
        return Some((x, y, sx));
    }
    let gap = sx.abs_diff(sy);
    if sx < sy {
        let Some(x) = expand(x, gap) else { return None };
        Some((x, y, sy))
    } else {
        let Some(y) = expand(y, gap) else { return None };
        Some((x, y, sx))
    }
}

/// Compare the aligned integers. If the coarser operand overflows
/// during expansion it lies strictly beyond every possible finer one.
#[inline]
pub(super) const fn compare_coefficients(x: i128, sx: i32, y: i128, sy: i32) -> Ordering {
    if let Some((a, b, _)) = aligned(x, sx, y, sy) {
        if a < b {
            Ordering::Less
        } else if a > b {
            Ordering::Greater
        } else {
            Ordering::Equal
        }
    } else {
        let less = if sx < sy { x < 0 } else { y > 0 };
        if less {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    }
}

/// Arithmetic and conversions shared by the runtime coefficient widths.
macro_rules! scaled {
    ($name:ident, $digits:literal, $construct:ident, $scale:ty, $n:literal, $bits:literal) => {
        runtime!($name, $digits, $scale, $n, $bits);
        impl $name {
            /// Try a signed sum at the common scale without negating MIN.
            #[inline]
            const fn direct_sum(self, b: Self, subtract: bool) -> Option<Self> {
                let Some((x, y, scale)) =
                    aligned(self.coefficient(), self.scale(), b.coefficient(), b.scale())
                else {
                    return None;
                };
                let n = if subtract {
                    x.checked_sub(y)
                } else {
                    x.checked_add(y)
                };
                let Some(n) = n else { return None };
                match Self::$construct(n, scale) {
                    Ok(z) => Some(z),
                    Err(_) => None,
                }
            }

            /// Sign, magnitude and scale.
            const fn parts(self) -> (bool, [u64; $n], i64) {
                let c = self.coefficient();
                (c < 0, magnitude(c), self.scale() as i64)
            }

            /// Pack a magnitude below 2^BITS, or the most negative integer, at
            /// a scale in range.
            const fn fitted(neg: bool, z: Option<fit::Fitted<$n>>) -> Option<Self> {
                let Some((m, scale)) = z else { return None };
                let m = join(m) as i128;
                let n = if neg { m.wrapping_neg() } else { m };
                let z = Self::pack(n, scale as i32);
                debug_assert!(z.coefficient() == n && z.scale() as i64 == scale);
                Some(z)
            }

            /// Check a rounded magnitude against the signed range.
            const fn narrow_limbs(
                m: [u64; 8],
                neg: bool,
                scale: i32,
            ) -> Result<Self, ConversionError> {
                let [a, b, c, d, e, f, g, h] = m;
                if c | d | e | f | g | h != 0 {
                    return Err(ConversionError::Range);
                }
                match signed(limbs::pair([a, b]), neg) {
                    Ok(n) => Self::$construct(n, scale),
                    Err(e) => Err(e),
                }
            }

            /// Exact input for scale changes and sums.
            const fn term(self) -> Value {
                self.fields().wide()
            }
            /// Zero with a preferred scale.
            const fn zero_at(s: i32) -> Result<Self, ConversionError> {
                Self::$construct(0, s)
            }
            /// Signed number of decimal places.
            pub const fn scale(self) -> i32 {
                self.stored_scale()
            }

            /// Raw signed integer, before applying the scale.
            pub const fn raw(self) -> i128 {
                self.coefficient()
            }

            /// Expand without losing trailing zeros.
            pub(crate) const fn fields(self) -> Decoded {
                let c = self.coefficient();
                Decoded::finite(c < 0, c.unsigned_abs(), -(self.scale() as i64))
            }

            /// Narrow directly from the original value, avoiding double rounding.
            const fn at(
                v: Value,
                scale: i32,
                r: Option<Rounding>,
            ) -> Result<Self, ConversionError> {
                let n = match v.scaled(scale, r) {
                    Ok(n) => n,
                    Err(e) => return Err(e),
                };
                match signed(n, v.neg) {
                    Ok(n) => Self::$construct(n, scale),
                    Err(e) => Err(e),
                }
            }

            /// Negate without changing the scale.
            ///
            /// # Errors
            ///
            /// Rejects the most negative coefficient.
            pub const fn checked_neg(self) -> Result<Self, ConversionError> {
                match self.coefficient().checked_neg() {
                    Some(c) => Self::$construct(c, self.scale()),
                    None => Err(ConversionError::Range),
                }
            }

            /// Multiply, rounding only when the full product does not fit.
            ///
            /// # Errors
            ///
            /// Rejects results outside the exponent and coefficient range.
            #[inline]
            pub const fn checked_mul(
                self,
                rhs: Self,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                self.runtime_product(rhs, Some(mode))
            }

            /// Multiply without rounding, preferring the sum of the scales.
            ///
            /// # Errors
            ///
            /// Rejects an unrepresentable exact product.
            #[inline]
            pub const fn checked_mul_exact(self, rhs: Self) -> Result<Self, ConversionError> {
                self.runtime_product(rhs, None)
            }

            /// Both the scale and signed coefficient must fit before returning.
            /// Otherwise fit the original exact product, including zero at an
            /// out-of-range preferred scale.
            #[inline]
            const fn runtime_product(
                self,
                rhs: Self,
                mode: Option<Rounding>,
            ) -> Result<Self, ConversionError> {
                if let Some(scale) = self.scale().checked_add(rhs.scale())
                    && let Some(m) = multiply(self.coefficient(), rhs.coefficient())
                    && let Ok(z) = Self::$construct(m, scale)
                {
                    return Ok(z);
                }
                self.rounded_product(rhs, mode)
            }

            /// Fit a product of any size. A separate function keeps its
            /// registers out of the short path.
            #[inline(never)]
            const fn rounded_product(
                self,
                rhs: Self,
                mode: Option<Rounding>,
            ) -> Result<Self, ConversionError> {
                let ((n, x, s), (m, y, t)) = (self.parts(), rhs.parts());
                let p = limbs::mul(x, y);
                if let Some(z) = Self::fitted(n != m, fit::fit::<Self, $n>(n != m, p, s + t, mode))
                {
                    return Ok(z);
                }
                self.general_product(rhs, mode)
            }

            /// Round in 512 bits, which also decides the errors.
            #[cold]
            #[inline(never)]
            const fn general_product(
                self,
                rhs: Self,
                mode: Option<Rounding>,
            ) -> Result<Self, ConversionError> {
                Self::fit(Value::product(self.fields(), rhs.fields()), mode)
            }

            /// Use the compact guarded divider.
            const fn const_quotient(self, b: Self) -> Result<Value, ConversionError> {
                quotient(self.fields(), b.fields())
            }

            /// Divide with as many significant digits as fit for inexact results.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor or overflow.
            pub const fn checked_div(
                self,
                rhs: Self,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                self.const_div(rhs, mode)
            }

            /// Divide directly to a chosen output scale with one rounding step.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor or overflow.
            pub const fn checked_div_to(
                self,
                rhs: Self,
                scale: i32,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                let a = self.fields();
                let b = rhs.fields();
                if b.coeff == 0 {
                    return Err(ConversionError::DivisionByZero);
                }
                let k = a.exp - b.exp + scale as i64;
                if k >= 0 && k <= 77 {
                    let neg = a.neg ^ b.neg;
                    let n = match Value::quotient_at(a.coeff, b.coeff, k as u32, neg, mode) {
                        Ok(n) => n,
                        Err(e) => return Err(e),
                    };
                    return match signed(n, neg) {
                        Ok(z) => Self::$construct(z, scale),
                        Err(e) => Err(e),
                    };
                }
                self.const_div_to(rhs, scale, mode)
            }

            /// Divide without rounding.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor, a repeating expansion or an unrepresentable quotient.
            pub const fn checked_div_exact(self, rhs: Self) -> Result<Self, ConversionError> {
                self.const_div_exact(rhs)
            }

            /// Exact remainder with the dividend's sign.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor.
            pub fn checked_rem(self, rhs: Self) -> Result<Self, ConversionError> {
                if let Some(z) = self.fitted_remainder(rhs) {
                    return Ok(z);
                }
                Self::fit(remainder(self.fields().wide(), rhs.fields().wide())?, None)
            }

            #[cfg(feature = "alloc")]
            /// Convert directly from an arbitrary coefficient at the best fitting scale.
            fn convert(x: &Decimal, r: Option<Rounding>) -> Result<Self, ConversionError> {
                if !x.is_finite() {
                    return Err(ConversionError::NonFinite);
                }
                if x.is_zero() {
                    return Self::$construct(
                        0,
                        x.scale()
                            .clamp(i64::from(Self::MIN_SCALE), i64::from(Self::MAX_SCALE))
                            as i32,
                    );
                }
                let s = candidate(
                    x.scale(),
                    x.adjusted(),
                    $digits,
                    Self::MIN_SCALE,
                    Self::MAX_SCALE,
                )?;
                let at = |s| Self::$construct(signed(super::rescale(x, s, r)?, x.neg)?, s);
                match at(s) {
                    Err(ConversionError::Range) if s > Self::MIN_SCALE => at(s - 1),
                    result => result,
                }
            }

            #[cfg(feature = "alloc")]
            /// Round an arbitrary decimal once to the finest fitting scale.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite values and overflow.
            pub fn round_from(x: &Decimal, mode: Rounding) -> Result<Self, ConversionError> {
                Self::convert(x, Some(mode))
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                literal::display(self.fields(), f, false)
            }
        }

        impl PartialEq for $name {
            fn eq(&self, other: &Self) -> bool {
                self.cmp(other).is_eq()
            }
        }
        impl Eq for $name {}
        impl PartialOrd for $name {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }
        impl Ord for $name {
            fn cmp(&self, other: &Self) -> Ordering {
                compare_coefficients(
                    self.coefficient(),
                    self.scale(),
                    other.coefficient(),
                    other.scale(),
                )
            }
        }
        impl Hash for $name {
            fn hash<H: Hasher>(&self, state: &mut H) {
                let mut c = self.coefficient();
                let mut s = if c == 0 { 0 } else { self.scale() };
                while c != 0 && s > Self::MIN_SCALE && c % 10 == 0 {
                    c /= 10;
                    s -= 1;
                }
                (c, s).hash(state);
            }
        }

        #[cfg(feature = "alloc")]
        impl From<$name> for Decimal {
            fn from(x: $name) -> Self {
                Self::new(x.coefficient(), x.scale())
            }
        }

        #[cfg(feature = "alloc")]
        impl TryFrom<&Decimal> for $name {
            type Error = ConversionError;
            fn try_from(x: &Decimal) -> Result<Self, ConversionError> {
                Self::convert(x, None)
            }
        }
    };
}

scaled!(Scaled96, 29, new, i32, 2, 95);

/// A signed 128-bit coefficient and a signed 32-bit decimal scale.
///
/// Arithmetic follows [`Scaled96`]. Every `i128` is a valid coefficient.
/// Each value occupies 20 bytes, including its scale.
#[derive(Clone, Copy, Default)]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct Scaled128 {
    /// Native bytes avoid i128 alignment padding in arrays. This is private
    /// storage, so the byte order never crosses a serialization boundary.
    coefficient: [u8; 16],
    /// Decimal places, including negative scales.
    scale: i32,
}

const _: () = assert!(size_of::<Scaled128>() == 20);

impl fmt::Debug for Scaled128 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scaled128")
            .field("coefficient", &self.coefficient())
            .field("scale", &self.scale)
            .finish()
    }
}

impl Scaled128 {
    /// Decode the stored scale.
    const fn stored_scale(self) -> i32 {
        self.scale
    }

    /// Most negative representable value.
    pub const MIN: Self = Self::new(i128::MIN, i32::MIN);
    /// Largest representable value.
    pub const MAX: Self = Self::new(i128::MAX, i32::MIN);
    /// Zero at scale zero.
    pub const ZERO: Self = Self::new(0, 0);

    /// Construct `coefficient × 10^(-scale)` exactly.
    pub const fn new(coefficient: i128, scale: i32) -> Self {
        Self {
            coefficient: coefficient.to_ne_bytes(),
            scale,
        }
    }

    /// Return the signed coefficient without rescaling.
    pub const fn coefficient(self) -> i128 {
        i128::from_ne_bytes(self.coefficient)
    }

    /// Construct from a coefficient and scale in range.
    const fn pack(coefficient: i128, scale: i32) -> Self {
        Self::new(coefficient, scale)
    }

    /// The full signed word needs no additional range check.
    const fn narrow(coefficient: i128, scale: i32) -> Result<Self, ConversionError> {
        Ok(Self::new(coefficient, scale))
    }
}

scaled!(Scaled128, 39, narrow, i32, 2, 127);

/// An eight-byte finite decimal with a signed 56-bit coefficient and
/// a signed 8-bit scale. The value is `coefficient × 10^(-scale)`.
/// Every bit pattern is valid. Arithmetic follows [`Scaled96`].
///
/// ```
/// use decimal::Compact64;
/// let amount = Compact64::new(1250, 2)?;
/// assert_eq!(amount.to_string(), "12.50");
/// assert_eq!(Compact64::from_bits(amount.to_bits()), amount);
/// # Ok::<(), decimal::ConversionError>(())
/// ```
#[derive(Clone, Copy, Debug, Default)]
#[repr(transparent)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct Compact64(u64);
const _: () = assert!(size_of::<Compact64>() == 8);

impl Compact64 {
    /// Minimum value at the coarsest scale.
    pub const MIN: Self = Self((1 << 63) | 0x80);
    /// Maximum value at the coarsest scale.
    pub const MAX: Self = Self(0x7fff_ffff_ffff_ff80);
    /// Zero with scale zero.
    pub const ZERO: Self = Self(0);
    /// Pack a coefficient and scale without normalization.
    ///
    /// # Errors
    ///
    /// Rejects coefficients outside signed 56 bits or scales outside signed 8 bits.
    pub const fn new(coefficient: i128, scale: i32) -> Result<Self, ConversionError> {
        let x = Self::pack(coefficient, scale);
        if x.coefficient() != coefficient || x.scale() != scale {
            Err(ConversionError::Range)
        } else {
            Ok(x)
        }
    }
    /// Construct from a coefficient and scale in range.
    const fn pack(coefficient: i128, scale: i32) -> Self {
        Self(((coefficient as u64) << 8) | scale as u8 as u64)
    }

    /// Decode a word with the scale in the low byte.
    pub const fn from_bits(bits: u64) -> Self {
        Self(bits)
    }
    /// The original packed representation, including redundant zeros.
    pub const fn to_bits(self) -> u64 {
        self.0
    }
    /// Sign-extended coefficient.
    pub const fn coefficient(self) -> i128 {
        ((self.0 as i64) >> 8) as i128
    }
    /// Sign-extend the low byte.
    const fn stored_scale(self) -> i32 {
        self.0 as i8 as i32
    }
}

scaled!(Compact64, 17, new, i8, 1, 55);

#[cfg(kani)]
mod proofs;
