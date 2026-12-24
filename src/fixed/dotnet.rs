//! Variable-scale arithmetic for the four-word decimal layout.

use core::{cmp::Ordering, fmt, ops, str::FromStr};

#[cfg(feature = "alloc")]
use super::rescale;
use super::{fit, kernel::rescaled};
use crate::{
    ConversionError, Rounding,
    bounded::{Value, compact::POW10},
    interchange::Decoded,
    limbs::{self, Term},
    literal,
};
#[cfg(feature = "alloc")]
use crate::{Decimal, Small};

/// A decimal with the four-word layout of `System.Decimal.GetBits`.
///
/// The first three words hold an unsigned 96-bit coefficient,
/// least significant word first. In the last word, bits 16 to
/// 23 hold the scale and bit 31 holds the sign. All other
/// bits must be zero. The scale ranges from 0 through 28.
///
/// Parsing and `TryFrom` require an exact value. Arithmetic
/// rounds to nearest with ties to even when necessary.
///
/// This is the only fixed-point type with operators. They panic on
/// overflow and zero divisors. Use the checked methods to handle errors.
///
/// # Examples
///
/// ```
/// use decimal::DotNetDecimal;
///
/// let x = DotNetDecimal::new(true, 1230, 2)?;
/// assert_eq!(x.to_bits(), [1230, 0, 0, 0x8002_0000]);
/// assert_eq!(x.to_string(), "-12.30");
/// # Ok::<(), decimal::ConversionError>(())
/// ```
#[derive(Copy, Clone, Default)]
#[repr(transparent)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::NoUninit, bytemuck::Zeroable))]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct DotNetDecimal(pub(crate) [u32; 4]);

/// Power of ten for a difference between two scales.
#[inline]
#[expect(clippy::indexing_slicing, reason = "scales differ by at most 28")]
const fn power(gap: u8) -> u128 {
    POW10[gap as usize]
}

impl fit::Format<2> for DotNetDecimal {
    const BITS: u32 = 96;
    const SCALES: (i64, i64) = (0, 28);
    const SIGNED: bool = false;
    const STRIPS: bool = true;
}

impl DotNetDecimal {
    /// Sign, magnitude and scale.
    const fn parts(self) -> (bool, [u64; 2], i64) {
        let m = limbs::unpair(self.coefficient());
        (self.is_sign_negative(), m, self.scale() as i64)
    }

    /// Sign, magnitude and exponent.
    pub(crate) const fn limb_term(self) -> Term<2> {
        let (neg, m, scale) = self.parts();
        (neg, m, -scale)
    }

    /// Store an exact number at a scale from 0 through 28, unless the
    /// coefficient does not fit.
    pub(crate) const fn from_limb_term((neg, m, e): Term<2>) -> Option<Self> {
        if limbs::pair(m) > Self::MAX_COEFFICIENT {
            return None;
        }
        Self::fitted(neg, Some((m, -e)))
    }

    /// Pack a magnitude below 2^96 at a scale in range.
    const fn fitted(neg: bool, z: Option<fit::Fitted<2>>) -> Option<Self> {
        match z {
            Some((m, scale)) => Some(Self::pack(neg, limbs::pair(m), scale as u8)),
            None => None,
        }
    }

    /// Divide nonzero numbers unless the general code has to decide the
    /// result.
    pub(super) const fn fitted_quotient(self, b: Self, mode: Option<Rounding>) -> Option<Self> {
        let ((n, x, s), (m, y, t)) = (self.parts(), b.parts());
        Self::fitted(n != m, fit::quotient::<Self, 2>(n != m, x, y, s - t, mode))
    }

    /// Multiply and round unless the general code has to decide the result.
    pub(super) const fn fitted_product(self, b: Self, mode: Option<Rounding>) -> Option<Self> {
        let ((n, x, s), (m, y, t)) = (self.parts(), b.parts());
        Self::fitted(
            n != m,
            fit::fit::<Self, 2>(n != m, limbs::mul(x, y), s + t, mode),
        )
    }

    /// Root at the finest scale that fits, unless exact.
    pub(crate) const fn rounded_root(self, mode: Rounding) -> Result<Self, ConversionError> {
        let (neg, a, _) = self.parts();
        if !limbs::is_zero(&a) {
            if neg {
                return Err(ConversionError::NonFinite);
            }
            if let Some(z) = self.fitted_root(mode) {
                return Ok(z);
            }
        }
        Self::fit(self.fields().wide().sqrt(40), Some(mode))
    }

    /// Take the root of a positive number unless the general code has
    /// to decide the result.
    pub(super) const fn fitted_root(self, mode: Rounding) -> Option<Self> {
        let (_, a, s) = self.parts();
        Self::fitted(false, fit::root::<Self, 2>(a, s, mode))
    }

    /// Move to a scale from 0 through 28, unless appending zeros overflows.
    pub(crate) const fn fitted_rescale(self, scale: i64, mode: Rounding) -> Option<Self> {
        let (neg, a, s) = self.parts();
        if scale < 0 {
            return None;
        }
        let scale = if scale > 28 { 28 } else { scale };
        match rescaled(neg, a, s - scale, Some(mode)) {
            Ok(m) if limbs::pair(m) <= Self::MAX_COEFFICIENT => Self::fitted(neg, Some((m, scale))),
            _ => None,
        }
    }

    /// Fuse multiplication and addition unless the general code has to
    /// decide the result.
    pub(super) const fn fitted_fma(self, b: Self, c: Self, mode: Rounding) -> Option<Self> {
        let ((n, x, s), (m, y, t)) = (self.parts(), b.parts());
        let p = (n != m, limbs::mul(x, y), s + t);
        let (n, m, s) = c.parts();
        match fit::fused::<Self, 2>(p, (n, (m, [0; 2]), s), Some(mode)) {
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
        match fit::fused::<Self, 2>(p, q, Some(mode)) {
            Some((neg, m, scale)) => Self::fitted(neg, Some((m, scale))),
            None => None,
        }
    }

    /// Smallest finite value.
    pub const MIN: Self = Self([u32::MAX, u32::MAX, u32::MAX, 1 << 31]);
    /// Largest finite value.
    pub const MAX: Self = Self([u32::MAX, u32::MAX, u32::MAX, 0]);
    /// Positive zero at scale zero.
    pub const ZERO: Self = Self([0; 4]);
    /// One at scale zero.
    pub const ONE: Self = Self([1, 0, 0, 0]);

    /// Maximum magnitude of the unscaled integer.
    pub const MAX_COEFFICIENT: u128 = (1 << 96) - 1;

    /// Constructs a decimal, preserving a possible negative zero.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the coefficient exceeds 96 bits
    /// or the scale exceeds 28.
    pub const fn new(
        negative: bool,
        coefficient: u128,
        scale: u8,
    ) -> Result<Self, ConversionError> {
        if coefficient > Self::MAX_COEFFICIENT || scale > 28 {
            return Err(ConversionError::Range);
        }
        Ok(Self([
            coefficient as u32,
            (coefficient >> 32) as u32,
            (coefficient >> 64) as u32,
            (negative as u32) << 31 | (scale as u32) << 16,
        ]))
    }

    /// Constructs a decimal from its four raw words.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Invalid`] if a reserved bit
    /// is set or the scale exceeds 28.
    pub const fn from_bits(words: [u32; 4]) -> Result<Self, ConversionError> {
        if words[3] & 0x7f00_ffff != 0 || (words[3] >> 16) & 255 > 28 {
            return Err(ConversionError::Invalid);
        }
        Ok(Self(words))
    }

    /// Returns the low, middle, high and flags words.
    pub const fn to_bits(self) -> [u32; 4] {
        self.0
    }

    /// Unsigned 96-bit coefficient.
    pub const fn coefficient(self) -> u128 {
        self.0[0] as u128 | (self.0[1] as u128) << 32 | (self.0[2] as u128) << 64
    }

    /// Decimal places.
    pub const fn scale(self) -> u8 {
        (self.0[3] >> 16) as u8
    }

    /// Raw sign bit.
    pub const fn is_sign_negative(self) -> bool {
        self.0[3] >> 31 != 0
    }

    /// Extract the signed magnitude and exponent without allocating.
    pub(crate) const fn fields(self) -> Decoded {
        Decoded::finite(
            self.is_sign_negative(),
            self.coefficient(),
            -(self.scale() as i64),
        )
    }

    /// Round directly from the exact intermediate. At most two candidate
    /// scales can fit a 29-digit coefficient near the 96-bit boundary.
    pub(crate) const fn fit(v: Value, r: Option<Rounding>) -> Result<Self, ConversionError> {
        if let Some(z) = Self::fitted(v.neg, fit::unchanged::<Self, 2>(v)) {
            return Ok(z);
        }
        if !v.exact_zero()
            && let Some(z) = Self::fitted(v.neg, fit::fit_value::<Self, 2>(&v, r))
        {
            return Ok(z);
        }
        let mut s = if v.e >= 0 {
            0
        } else if v.e < -28 {
            28
        } else {
            -v.e as u8
        };
        if !v.exact_zero() {
            let adj = v.adjusted();
            if adj > 28 {
                return Err(ConversionError::Range);
            }
            if 28 - adj < s as i64 {
                s = (28 - adj) as u8;
            }
        }
        let mut scale = s;
        loop {
            match v.scaled(scale as i32, r) {
                Ok(m) if m <= Self::MAX_COEFFICIENT => return Self::new(v.neg, m, scale),
                Err(ConversionError::Inexact) => return Err(ConversionError::Inexact),
                _ => {}
            }
            if scale == 0 {
                break;
            }
            scale -= 1;
        }
        Err(ConversionError::Range)
    }

    #[cfg(feature = "alloc")]
    /// Find the finest fitting scale. Without a rounding mode require exact
    /// conversion.
    fn from_decimal(x: &Decimal, r: Option<Rounding>) -> Result<Self, ConversionError> {
        if !x.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        // Try the finest scale first. Each attempt starts
        // with the original value. Rounding a previous attempt
        // could turn an inexact result into a false midpoint.
        let mut start = x.scale().clamp(0, 28);
        // With rounding, a scale that leaves 30 or more digits can only be
        // out of range, which one step can skip. Exact conversions report
        // the first scale that loses a digit, so they have to try each one.
        if r.is_some() && x.precision() > 29 {
            start = start.min(28 - x.adjusted());
        }
        let Ok(start) = u8::try_from(start) else {
            return Err(ConversionError::Range);
        };
        for s in (0..=start).rev() {
            match rescale(x, i32::from(s), r) {
                Ok(m) if m <= Self::MAX_COEFFICIENT => return Self::new(x.neg, m, s),
                Err(ConversionError::Inexact) => return Err(ConversionError::Inexact),
                _ => {}
            }
        }
        Err(ConversionError::Range)
    }

    #[cfg(feature = "alloc")]
    /// Converts with a single rounding at the finest scale that fits.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::NonFinite`] for special values or
    /// [`ConversionError::Range`] if no scale fits.
    pub fn round_from(x: &Decimal, r: Rounding) -> Result<Self, ConversionError> {
        Self::from_decimal(x, Some(r))
    }

    /// Coefficient of at most 64 bits.
    #[inline]
    const fn word(self) -> Option<u64> {
        let [low, mid, high, _] = self.0;
        if high == 0 {
            Some((mid as u64) << 32 | low as u64)
        } else {
            None
        }
    }

    /// Store fields that are already within the limits.
    #[inline]
    const fn pack(neg: bool, m: u128, scale: u8) -> Self {
        Self([
            m as u32,
            (m >> 32) as u32,
            (m >> 64) as u32,
            (neg as u32) << 31 | (scale as u32) << 16,
        ])
    }

    /// Word-sized magnitudes at the finer of the two scales. The scaled one
    /// is below 2^64 × 10^19, which leaves room to add the other.
    #[inline]
    const fn align_words(self, b: Self) -> Option<(u128, u128, u8)> {
        let (Some(x), Some(y)) = (self.word(), b.word()) else {
            return None;
        };
        let (s, t) = (self.scale(), b.scale());
        let gap = s.abs_diff(t);
        if gap > 19 {
            return None;
        }
        // Scale both, one of them by one, since either can be the coarser.
        let power = power(gap) as u64;
        let finest = s >= t;
        let (p, q, scale) = if finest { (1, power, s) } else { (power, 1, t) };
        Some((x as u128 * p as u128, y as u128 * q as u128, scale))
    }

    /// Prices and quantities take the short path. Its results are the same
    /// as those of [`Self::add_sub_general`].
    #[inline]
    const fn add_sub(self, b: Self, sub: bool) -> Result<Self, ConversionError> {
        if let Some((x, y, scale)) = self.align_words(b) {
            let (n, m) = (self.is_sign_negative(), b.is_sign_negative() ^ sub);
            let (neg, z) = if n == m {
                (n, x + y)
            } else if x >= y {
                (n, x - y)
            } else {
                (m, y - x)
            };
            if z <= Self::MAX_COEFFICIENT {
                // A zero sum is positive, even for two negative zeros.
                return Ok(Self::pack(neg && z != 0, z, scale));
            }
        }
        self.add_sub_general(b, sub)
    }

    /// Add on limbs at the finer scale, and round once if needed.
    #[inline(never)]
    const fn add_sub_general(self, b: Self, sub: bool) -> Result<Self, ConversionError> {
        let ((n, x, s), (m, y, t)) = (self.parts(), b.parts());
        let half = Some(Rounding::HalfEven);
        if let Some((neg, m, scale)) =
            fit::fused::<Self, 2>((n, (x, [0; 2]), s), (m != sub, (y, [0; 2]), t), half)
            && let Some(z) = Self::fitted(neg, Some((m, scale)))
        {
            return Ok(z);
        }
        self.general_sum(b, sub)
    }

    /// Round a sum in 512 bits, which also decides the errors.
    #[cold]
    #[inline(never)]
    const fn general_sum(self, b: Self, sub: bool) -> Result<Self, ConversionError> {
        let mut y = b.fields();
        // A zero sum is positive, even for two negative zeros.
        y.neg = (y.neg != sub) && y.coeff != 0;
        Self::fit(
            self.fields().wide().sum(y.wide(), false),
            Some(Rounding::HalfEven),
        )
    }

    /// Checked addition.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the rounded sum exceeds the
    /// coefficient range.
    #[inline]
    pub const fn checked_add(self, b: Self) -> Result<Self, ConversionError> {
        self.add_sub(b, false)
    }

    /// Checked subtraction.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the rounded difference exceeds
    /// the coefficient range.
    #[inline]
    pub const fn checked_sub(self, b: Self) -> Result<Self, ConversionError> {
        self.add_sub(b, true)
    }

    /// Checked multiplication.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the rounded product exceeds the
    /// coefficient range.
    #[inline]
    pub const fn checked_mul(self, b: Self) -> Result<Self, ConversionError> {
        self.checked_mul_round(b, Rounding::HalfEven)
    }

    /// Compute the product with explicit rounding.
    ///
    /// # Errors
    ///
    /// Rejects overflow.
    #[inline]
    pub const fn checked_mul_round(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        let scale = self.scale() + b.scale();
        if let (Some(x), Some(y)) = (self.word(), b.word())
            && scale <= 28
        {
            let m = x as u128 * y as u128;
            if m <= Self::MAX_COEFFICIENT {
                let neg = self.is_sign_negative() ^ b.is_sign_negative();
                return Ok(Self::pack(neg, m, scale));
            }
        }
        self.mul_general(b, mode)
    }

    /// A product that needs neither rounding nor another scale.
    #[inline]
    const fn whole_product(self, b: Self) -> Option<Self> {
        let scale = self.scale() + b.scale();
        if scale <= 28
            && let Some(m) = self.coefficient().checked_mul(b.coefficient())
            && m <= Self::MAX_COEFFICIENT
        {
            let neg = self.is_sign_negative() ^ b.is_sign_negative();
            return Some(Self::pack(neg, m, scale));
        }
        None
    }

    /// Round a product of any size.
    const fn mul_general(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        if let Some(z) = self.whole_product(b) {
            return Ok(z);
        }
        if let Some(z) = self.fitted_product(b, Some(mode)) {
            return Ok(z);
        }
        self.general_product(b, mode)
    }

    /// Round a product in 512 bits, which also decides the errors.
    #[cold]
    #[inline(never)]
    const fn general_product(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        Self::fit(Value::product(self.fields(), b.fields()), Some(mode))
    }

    /// Checked division. Trailing zeros stop at the preferred scale.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor with [`ConversionError::DivisionByZero`] and an
    /// oversized quotient with [`ConversionError::Range`].
    pub const fn checked_div(self, b: Self) -> Result<Self, ConversionError> {
        self.checked_div_round(b, Rounding::HalfEven)
    }

    /// Compute the quotient with explicit rounding.
    ///
    /// # Errors
    ///
    /// Rejects overflow and zero divisors.
    pub const fn checked_div_round(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        if b.coefficient() == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        let neg = self.is_sign_negative() ^ b.is_sign_negative();
        let preferred = self.scale().saturating_sub(b.scale());
        let a = self.coefficient();
        if a == 0 {
            return Self::new(neg, 0, preferred);
        }
        if let Some(z) = self.fitted_quotient(b, Some(mode)) {
            return Ok(z);
        }
        let v = Value::quotient(self.fields(), b.fields(), 30);
        let q = match Self::fit(v, Some(mode)) {
            Ok(q) => q,
            Err(e) => return Err(e),
        };
        let most = q.scale().saturating_sub(preferred) as i64;
        let (m, zeros) = fit::strip::<2>(limbs::unpair(q.coefficient()), most);
        Self::new(neg, limbs::pair(m), q.scale() - zeros as u8)
    }

    /// Divide with explicit rounding.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor or overflow.
    pub const fn const_div(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        self.checked_div_round(b, mode)
    }

    /// Exact signed remainder in a constant expression.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor.
    pub const fn const_rem(self, b: Self) -> Result<Self, ConversionError> {
        if b.coefficient() == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        let ((neg, x, s), (_, y, t)) = (self.parts(), b.parts());
        if let Some(z) = Self::fitted(neg, fit::remainder((x, s), (y, t))) {
            return Ok(z);
        }
        match crate::traits::integer::truncating(self.fields().wide(), b.fields().wide()).1 {
            Ok(r) => Self::fit(r, None),
            Err(e) => Err(e),
        }
    }

    /// Multiply without rounding the coefficient.
    ///
    /// # Errors
    ///
    /// Rejects an inexact product or overflow.
    pub const fn checked_mul_exact(self, b: Self) -> Result<Self, ConversionError> {
        if let Some(z) = self.whole_product(b) {
            return Ok(z);
        }
        Self::fit(Value::product(self.fields(), b.fields()), None)
    }

    /// Divide without rounding the coefficient.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor, an inexact quotient or overflow.
    pub const fn checked_div_exact(self, b: Self) -> Result<Self, ConversionError> {
        if b.coefficient() == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        if self.coefficient() == 0 {
            return self.checked_div(b);
        }
        let q = Value::quotient(self.fields(), b.fields(), 30);
        Self::fit(q, None)
    }

    /// Exact remainder.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::DivisionByZero`] for a zero divisor.
    pub const fn checked_rem(self, b: Self) -> Result<Self, ConversionError> {
        self.const_rem(b)
    }
}

#[cfg(feature = "alloc")]
impl From<DotNetDecimal> for Decimal {
    fn from(x: DotNetDecimal) -> Self {
        Self::raw(
            x.is_sign_negative(),
            Small(x.coefficient()),
            -i64::from(x.scale()),
        )
    }
}

#[cfg(feature = "alloc")]
impl TryFrom<&Decimal> for DotNetDecimal {
    type Error = ConversionError;

    fn try_from(x: &Decimal) -> Result<Self, ConversionError> {
        Self::from_decimal(x, None)
    }
}

impl FromStr for DotNetDecimal {
    type Err = ConversionError;

    fn from_str(s: &str) -> Result<Self, ConversionError> {
        Self::parse_exact(s)
    }
}

impl fmt::Display for DotNetDecimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        literal::display(self.fields(), f, true)
    }
}

impl PartialEq for DotNetDecimal {
    fn eq(&self, b: &Self) -> bool {
        self.cmp(b).is_eq()
    }
}

impl Eq for DotNetDecimal {}

impl PartialOrd for DotNetDecimal {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}

impl Ord for DotNetDecimal {
    #[inline]
    fn cmp(&self, b: &Self) -> Ordering {
        if let Some((x, y, _)) = self.align_words(*b) {
            // Both zeros are equal, whatever their signs.
            let negative = (
                self.is_sign_negative() && x != 0,
                b.is_sign_negative() && y != 0,
            );
            return match negative {
                (false, false) => x.cmp(&y),
                (true, true) => y.cmp(&x),
                (true, false) => Ordering::Less,
                (false, true) => Ordering::Greater,
            };
        }
        self.cmp_general(b)
    }
}

impl DotNetDecimal {
    /// Compare coefficients of any size.
    fn cmp_general(&self, b: &Self) -> Ordering {
        self.fields().compare(b.fields()).unwrap_or(Ordering::Equal)
    }
}

impl DotNetDecimal {
    /// Reverse the sign, including the sign of zero.
    ///
    /// # Errors
    ///
    /// Always succeeds. The sign occupies a separate bit.
    pub const fn checked_neg(self) -> Result<Self, ConversionError> {
        Ok(self.flip_sign())
    }

    /// Preserve every magnitude and scale bit.
    const fn flip_sign(mut self) -> Self {
        self.0[3] ^= 1 << 31;
        self
    }
}

/// Print the number, so that logs and derived `Debug` output are readable.
impl fmt::Debug for DotNetDecimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(self, f)
    }
}

impl ops::Neg for DotNetDecimal {
    type Output = Self;

    fn neg(self) -> Self {
        self.flip_sign()
    }
}

impl ops::Neg for &DotNetDecimal {
    type Output = DotNetDecimal;

    fn neg(self) -> DotNetDecimal {
        -*self
    }
}

impl core::hash::Hash for DotNetDecimal {
    fn hash<H: core::hash::Hasher>(&self, state: &mut H) {
        // Numerical equality ignores both zero signs and redundant scale.
        let (mut m, mut scale) = (self.coefficient(), self.scale());
        // Most values have nothing to remove.
        if scale != 0 && m.is_multiple_of(10) {
            let (q, zeros) = fit::strip::<2>(limbs::unpair(m), i64::from(scale));
            (m, scale) = (limbs::pair(q), scale - zeros as u8);
        }
        (self.is_sign_negative() && m != 0, m, scale).hash(state);
    }
}

/// Each short path must agree with the general code, including the scale and
/// the sign of zero.
#[cfg(test)]
mod tests {
    use super::{DotNetDecimal as D, Rounding};

    /// Coefficients around the limits of the short paths.
    fn values() -> impl Iterator<Item = D> + Clone {
        let limits = [
            0,
            1,
            5,
            99_999,
            1 << 32,
            1 << 63,
            1 << 64,
            1 << 76,
            D::MAX_COEFFICIENT,
        ];
        limits
            .into_iter()
            .flat_map(|m| [m.saturating_sub(1), m, (m + 1).min(D::MAX_COEFFICIENT)])
            .flat_map(|m| [0, 1, 2, 8, 9, 14, 19, 20, 27, 28].map(|s| (m, s)))
            .flat_map(|(m, s)| [false, true].map(|neg| D::new(neg, m, s).unwrap()))
    }

    /// Every zero sum is positive at the finer scale, however far apart the
    /// scales are and however many digits cancel.
    #[test]
    fn zero_sums_are_positive() {
        use super::DotNetDecimal;
        for s in 0..=28u8 {
            for t in 0..=28u8 {
                let finer = s.max(t);
                let want = DotNetDecimal::new(false, 0, finer).unwrap().to_bits();
                for (n, m) in [(false, false), (false, true), (true, false), (true, true)] {
                    let x = DotNetDecimal::new(n, 0, s).unwrap();
                    let y = DotNetDecimal::new(m, 0, t).unwrap();
                    assert_eq!(x.checked_add(y).unwrap().to_bits(), want);
                    assert_eq!(x.checked_sub(y).unwrap().to_bits(), want);
                }
                // The same number with as many digits as fit at both scales.
                let power = |k: u8| 10u128.pow(u32::from(k));
                let (gap, m) = (s.abs_diff(t), 7 * power(28 - s.abs_diff(t)));
                let coefficient = |k: u8| if k == finer { m * power(gap) } else { m };
                let x = DotNetDecimal::new(true, coefficient(s), s).unwrap();
                let y = DotNetDecimal::new(true, coefficient(t), t).unwrap();
                assert_eq!(x.checked_sub(y).unwrap().to_bits(), want, "{x} - {y}");
            }
        }
    }

    #[test]
    fn short_paths_match_the_general_code() {
        let mut short = 0;
        for a in values() {
            for b in values() {
                let bits = |x: Result<D, _>| x.map(D::to_bits);
                for sub in [false, true] {
                    assert_eq!(bits(a.add_sub(b, sub)), bits(a.add_sub_general(b, sub)));
                }
                let mode = Rounding::HalfEven;
                assert_eq!(
                    bits(a.checked_mul_round(b, mode)),
                    bits(a.mul_general(b, mode))
                );
                assert_eq!(a.cmp(&b), a.cmp_general(&b), "{a} {b}");
                short += usize::from(a.align_words(b).is_some());
            }
        }
        assert!(short > 50_000, "{short}");
    }
}
