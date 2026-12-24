//! Fixed decimals with a declared decimal precision.
use core::{cmp::Ordering, fmt, str::FromStr};

use hybrid_array::{Array, ArraySize, typenum::U};
use ruint::aliases::U256;

use super::{Fixed64, Fixed128, Fixed256};
#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{
    ConversionError, Rounding,
    bounded::{POWERS, Value, Wide},
};

/// Supported base-10^18 array lengths for exact reductions.
#[doc(hidden)]
pub trait BinCount: ArraySize<ArrayType<i64>: Copy + Send + Sync> {
    /// Empty bins, available during constant evaluation.
    const EMPTY: Array<i64, Self>;
}

impl<const N: usize, Size: ArraySize<ArrayType<i64> = [i64; N]>> BinCount for Size {
    const EMPTY: Array<i64, Self> = Array([0; N]);
}

/// A supported decimal precision. Generic callers use `where (): NumericPrecision<P>`.
/// The crate provides exactly the implementations for 1 through 76.
///
/// ```
/// use decimal::{Numeric, NumericPrecision};
///
/// const fn zero<const P: i16>() -> Numeric<P, 2>
/// where
///     (): NumericPrecision<P>,
/// {
///     Numeric::ZERO
/// }
/// assert_eq!(zero::<9>(), Numeric::<9, 2>::ZERO);
/// ```
pub trait NumericPrecision<const P: i16> {
    /// Minimum number of bytes that hold the signed coefficient.
    #[doc(hidden)]
    type Width: ArraySize<ArrayType<u8>: Copy + Send + Sync>;
    /// Capacity for an exact sum at this precision.
    #[doc(hidden)]
    type SumBins: BinCount;
    /// Capacity for an exact sum of products at this precision.
    #[doc(hidden)]
    type DotBins: BinCount;
    /// Inline storage initialized to zero for constant evaluation.
    #[doc(hidden)]
    const ZERO: Array<u8, Self::Width>;
}

/// A P-digit magnitude needs bit_len(10^P) bits because 10^P is never
/// a power of two for positive P. Reserve one more bit for the sign.
#[expect(
    clippy::indexing_slicing,
    reason = "only called with literal precisions 1 through 76"
)]
const fn width(p: usize) -> usize {
    (POWERS[p].bit_len() + 1).div_ceil(8)
}

/// Evaluate widths on literals so stable Rust never needs a generic const expression.
macro_rules! precisions {
    ($($p:literal),+ $(,)?) => {$(
        impl NumericPrecision<$p> for () {
            type Width = U<{width($p)}>;
            // Equal scales require no alignment. Each accepted sum of
            // absolute values is < 10^20 * 10^P (10^(2P) for products)
            // since the checked count is at most u64::MAX < 10^20.
            type SumBins = U<{($p + 20_usize).div_ceil(18)}>;
            type DotBins = U<{(2 * $p + 20_usize).div_ceil(18)}>;
            const ZERO: Array<u8, Self::Width> = Array([0; width($p)]);
        }
    )+};
}
precisions!(
    1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26,
    27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48, 49, 50,
    51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71, 72, 73, 74,
    75, 76,
);

/// Run an operation at the narrowest fixed width that holds every P-digit
/// coefficient. An overflow of that width also exceeds the decimal bound.
macro_rules! narrowest {
    ($a:ident, $b:ident, $mode:ident, $op:ident, $out:ident) => {{
        if P <= 18 {
            return match $a.fixed64().$op::<B, $out>($b.fixed64(), $mode) {
                Ok(x) => Numeric::from_i128(x.raw() as i128),
                Err(e) => Err(e),
            };
        }
        if P <= 38 {
            return match $a.fixed128().$op::<B, $out>($b.fixed128(), $mode) {
                Ok(x) => Numeric::from_i128(x.raw()),
                Err(e) => Err(e),
            };
        }
        match $a.into_fixed().$op::<B, $out>($b.into_fixed(), $mode) {
            Ok(x) => Numeric::checked(x),
            Err(e) => Err(e),
        }
    }};
}

/// The same for a single operand at its own scale.
macro_rules! narrow {
    ($a:ident, |$x:ident| $e:expr) => {{
        if P <= 18 {
            let $x = $a.fixed64();
            return match $e {
                Ok(x) => Numeric::from_i128(x.raw() as i128),
                Err(e) => Err(e),
            };
        }
        if P <= 38 {
            let $x = $a.fixed128();
            return match $e {
                Ok(x) => Numeric::from_i128(x.raw()),
                Err(e) => Err(e),
            };
        }
        let $x = $a.into_fixed();
        match $e {
            Ok(x) => Numeric::checked(x),
            Err(e) => Err(e),
        }
    }};
}

/// A signed coefficient with at most `P` decimal digits and scale `S`.
///
/// Precision is checked after rounding. Parsing is exact. The range is
/// symmetric, from `-(10^P - 1)` through `10^P - 1` in units of `10^-S`.
/// Negative scales and scales greater than precision are allowed.
/// Storage takes the smallest whole number of bytes that can hold every
/// signed coefficient at precision `P` (1 through 76). A generic precision
/// requires the bound `(): NumericPrecision<P>`. The raw API always uses
/// four sign-extended words, independent of the storage width.
///
/// ```
/// use decimal::{ConversionError, DecimalConvert, Numeric, Rounding, Scaled96};
/// type Price = Numeric<5, 2>;
/// let value: Scaled96 = "999.995".parse()?;
/// assert_eq!(Price::try_from_rounded(&value, Rounding::HalfEven),
///            Err(ConversionError::Range));
/// # Ok::<(), ConversionError>(())
/// ```
///
/// ```compile_fail
/// let _ = decimal::Numeric::<77, 0>::ZERO;
/// ```
#[derive(Clone, Copy, Eq, PartialEq, Hash)]
#[repr(transparent)]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct Numeric<const P: i16, const S: i16>(
    pub(crate) Array<u8, <() as NumericPrecision<P>>::Width>,
)
where
    (): NumericPrecision<P>;

impl<const P: i16, const S: i16> fmt::Debug for Numeric<P, S>
where
    (): NumericPrecision<P>,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("Numeric").field(&self.into_fixed()).finish()
    }
}

impl<const P: i16, const S: i16> Ord for Numeric<P, S>
where
    (): NumericPrecision<P>,
{
    fn cmp(&self, other: &Self) -> Ordering {
        // Both magnitudes are below 10^18 < 2^63. Avoid comparing
        // redundant sign words on targets with 64-bit registers.
        if P <= 18 {
            return (self.compact() as i64).cmp(&(other.compact() as i64));
        }
        if P <= 38 {
            return self.compact().cmp(&other.compact());
        }
        self.into_fixed().cmp(&other.into_fixed())
    }
}

impl<const P: i16, const S: i16> PartialOrd for Numeric<P, S>
where
    (): NumericPrecision<P>,
{
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<const P: i16, const S: i16> Numeric<P, S>
where
    (): NumericPrecision<P>,
{
    /// Declared decimal precision, including zeros after the decimal point.
    pub const PRECISION: i16 = {
        assert!(P >= 1 && P <= 76, "precision must be in 1..=76");
        P
    };
    /// Signed number of decimal places.
    pub const SCALE: i16 = S;
    /// First excluded coefficient magnitude.
    #[expect(
        clippy::indexing_slicing,
        reason = "PRECISION is checked during constant evaluation"
    )]
    const LIMIT: Wide = POWERS[Self::PRECISION as usize];
    /// Largest positive value at the declared scale.
    pub const MAX: Self = {
        let [a, b, c, d, ..] = Self::LIMIT.wrapping_sub(Wide::ONE).into_limbs();
        Self::pack([a, b, c, d])
    };
    /// Smallest negative value at the declared scale.
    pub const MIN: Self = {
        let [a, b, c, d, ..] = Wide::ONE.wrapping_sub(Self::LIMIT).into_limbs();
        Self::pack([a, b, c, d])
    };
    /// Zero at the declared scale.
    pub const ZERO: Self = Self(<() as NumericPrecision<P>>::ZERO);

    /// Drop only redundant sign bytes after checking the decimal bound.
    const fn pack(words: [u64; 4]) -> Self {
        let src = U256::from_limbs(words).to_le_bytes::<32>();
        let mut out = Self::ZERO;
        let bytes = out.0.as_mut_slice();
        bytes.copy_from_slice(src.split_at(bytes.len()).0);
        out
    }

    /// Construct from four little-endian two's-complement words.
    ///
    /// # Errors
    ///
    /// Rejects a coefficient with more than P digits.
    pub const fn from_raw(words: [u64; 4]) -> Result<Self, ConversionError> {
        Self::checked(Fixed256::from_raw(words))
    }
    /// Sign-extend a coefficient without rescaling.
    ///
    /// # Errors
    ///
    /// Rejects a coefficient with more than P digits.
    pub const fn from_i128(n: i128) -> Result<Self, ConversionError> {
        if P <= 38 && n.unsigned_abs() >= const { 10u128.saturating_pow(P as u32) } {
            return Err(ConversionError::Range);
        }
        Ok(Self::pack(Fixed256::<S>::from_i128(n).raw()))
    }
    /// Load at most 16 bytes and extend the top stored bit arithmetically.
    /// Callers select this path only for precisions through 38.
    const fn compact(self) -> i128 {
        let bytes = self.0.as_slice();
        let mut out = [0; 16];
        out.split_at_mut(bytes.len()).0.copy_from_slice(bytes);
        let shift = (16 - bytes.len()) * 8;
        (i128::from_le_bytes(out) << shift) >> shift
    }

    /// The coefficient in little-endian two's-complement words.
    pub const fn raw(self) -> [u64; 4] {
        if P <= 38 {
            return Fixed256::<S>::from_i128(self.compact()).raw();
        }
        let bytes = self.0.as_slice();
        let mut out = [if self.is_sign_negative() { 0xff } else { 0 }; 32];
        out.split_at_mut(bytes.len()).0.copy_from_slice(bytes);
        U256::from_le_bytes(out).into_limbs()
    }
    /// Sign of the coefficient.
    pub const fn is_sign_negative(self) -> bool {
        matches!(self.0.as_slice().last(), Some(0x80..=0xff))
    }
    /// Unconstrained fixed-point representation.
    pub const fn into_fixed(self) -> Fixed256<S> {
        Fixed256::from_raw(self.raw())
    }
    /// Full-width input to generic arithmetic.
    pub(crate) const fn fields(self) -> Value {
        self.into_fixed().fields()
    }
    /// Input to mixed-scale arithmetic.
    pub(super) const fn mixed_term(self) -> Value {
        self.fields()
    }
    /// Both operands have the same scale.
    pub(crate) fn cmp_abs(self, b: Self) -> Ordering {
        if P <= 38 {
            return self
                .compact()
                .unsigned_abs()
                .cmp(&b.compact().unsigned_abs());
        }
        self.fields().m.cmp(&b.fields().m)
    }
    /// Every valid coefficient for P <= 38 fits in i128. Fixed128 rounds
    /// wide intermediates before narrowing, so a signed overflow there
    /// also exceeds the decimal bound. Check the tighter bound on success.
    pub(crate) const fn fixed128(self) -> Fixed128<S> {
        Fixed128::from_raw(self.compact())
    }
    /// Check a result from the wide coefficient kernel.
    const fn checked(x: Fixed256<S>) -> Result<Self, ConversionError> {
        if crate::bounded::greater(Self::LIMIT, x.fields().m) {
            Ok(Self::pack(x.raw()))
        } else {
            Err(ConversionError::Range)
        }
    }
    /// Round at the destination scale once before applying the constraint.
    pub(crate) const fn fit(v: Value, mode: Option<Rounding>) -> Result<Self, ConversionError> {
        match Fixed256::fit(v, mode) {
            Ok(x) => Self::checked(x),
            Err(e) => Err(e),
        }
    }
    /// Negate a coefficient. The decimal bounds are symmetric.
    ///
    /// # Errors
    ///
    /// The checked signature is shared with the other fixed-point types.
    pub const fn checked_neg(self) -> Result<Self, ConversionError> {
        if P <= 38 {
            return match self.compact().checked_neg() {
                Some(n) => Self::from_i128(n),
                None => Err(ConversionError::Range),
            };
        }
        match self.into_fixed().checked_neg() {
            Ok(x) => Self::checked(x),
            Err(e) => Err(e),
        }
    }
    /// Two nine-digit magnitudes sum to less than 2^31. Two
    /// eighteen-digit magnitudes sum to less than 2^63. In both
    /// cases only the declared decimal precision can overflow.
    const fn narrow_sum<const SUB: bool>(self, b: Self) -> Result<Self, ConversionError> {
        let n = if P <= 9 {
            let (x, y) = (self.compact() as i32, b.compact() as i32);
            (if SUB { x - y } else { x + y }) as i64
        } else {
            let (x, y) = (self.compact() as i64, b.compact() as i64);
            if SUB { x - y } else { x + y }
        };
        if n.unsigned_abs() >= const { 10u64.saturating_pow(P as u32) } {
            return Err(ConversionError::Range);
        }
        Ok(Self::pack(Fixed256::<S>::from_i128(n as i128).raw()))
    }

    /// Exact sum.
    ///
    /// # Errors
    ///
    /// Rejects overflow.
    pub const fn checked_add(self, b: Self) -> Result<Self, ConversionError> {
        if P <= 18 {
            return self.narrow_sum::<false>(b);
        }
        if P <= 38 {
            return match self.compact().checked_add(b.compact()) {
                Some(n) => Self::from_i128(n),
                None => Err(ConversionError::Range),
            };
        }
        match self.into_fixed().checked_add(b.into_fixed()) {
            Ok(x) => Self::checked(x),
            Err(e) => Err(e),
        }
    }
    /// Exact difference.
    ///
    /// # Errors
    ///
    /// Rejects overflow.
    pub const fn checked_sub(self, b: Self) -> Result<Self, ConversionError> {
        if P <= 18 {
            return self.narrow_sum::<true>(b);
        }
        if P <= 38 {
            return match self.compact().checked_sub(b.compact()) {
                Some(n) => Self::from_i128(n),
                None => Err(ConversionError::Range),
            };
        }
        match self.into_fixed().checked_sub(b.into_fixed()) {
            Ok(x) => Self::checked(x),
            Err(e) => Err(e),
        }
    }
    /// Load a coefficient that fits one word.
    pub(crate) const fn fixed64(self) -> Fixed64<S> {
        Fixed64::from_raw(self.compact() as i64)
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
        if P <= 18 {
            let (a, b, c, d) = (self.fixed64(), b.fixed64(), c.fixed64(), d.fixed64());
            return Self::from_narrow(a.fitted_products(b, c, d, sub, mode));
        }
        if P <= 38 {
            let (a, b, c, d) = (self.fixed128(), b.fixed128(), c.fixed128(), d.fixed128());
            return Self::from_native(a.fitted_products(b, c, d, sub, mode));
        }
        let (a, b, c, d) = (
            self.into_fixed(),
            b.into_fixed(),
            c.into_fixed(),
            d.into_fixed(),
        );
        Self::from_wide(a.fitted_products(b, c, d, sub, mode))
    }

    /// Check the precision of a result at 64 bits.
    pub(crate) const fn from_narrow(z: Option<Fixed64<S>>) -> Option<Self> {
        match z {
            Some(z) => match Self::from_i128(z.raw() as i128) {
                Ok(z) => Some(z),
                Err(_) => None,
            },
            None => None,
        }
    }
    /// Check the precision of a result at 128 bits.
    pub(crate) const fn from_native(z: Option<Fixed128<S>>) -> Option<Self> {
        match z {
            Some(z) => match Self::from_i128(z.raw()) {
                Ok(z) => Some(z),
                Err(_) => None,
            },
            None => None,
        }
    }
    /// Check the precision of a result at 256 bits.
    pub(crate) const fn from_wide(z: Option<Fixed256<S>>) -> Option<Self> {
        match z {
            Some(z) => match Self::checked(z) {
                Ok(z) => Some(z),
                Err(_) => None,
            },
            None => None,
        }
    }
    /// Round to a multiple of 10^places units, for a positive number of
    /// places.
    pub(crate) const fn coarsened(
        self,
        places: i64,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        narrow!(self, |x| x.coarsened(places, mode))
    }
    /// Move to another scale at compile time.
    pub(super) const fn moved<const OUT: i16>(
        self,
        mode: Option<Rounding>,
    ) -> Result<Numeric<P, OUT>, ConversionError> {
        narrow!(self, |x| x.moved::<OUT>(mode))
    }
    /// Drop places of the coefficient, or append them if negative.
    pub(crate) const fn shifted(
        self,
        places: i64,
        mode: Option<Rounding>,
    ) -> Result<Self, ConversionError> {
        narrow!(self, |x| x.shifted(places, mode))
    }
    /// Take the root at the narrowest fixed width, as in [`Self::checked_mul`].
    pub(crate) const fn rounded_root(self, mode: Rounding) -> Result<Self, ConversionError> {
        narrow!(self, |x| x.rounded_root(mode))
    }
    /// Round a product at scale S.
    ///
    /// # Errors
    ///
    /// Rejects overflow.
    #[inline]
    pub const fn checked_mul(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        self.checked_mul_to(b, mode)
    }
    /// Multiply at full width, then round directly to the output scale.
    ///
    /// # Errors
    ///
    /// Rejects overflow of the final coefficient.
    #[inline]
    pub const fn checked_mul_to<const B: i16, const OUT: i16>(
        self,
        rhs: Numeric<P, B>,
        mode: Rounding,
    ) -> Result<Numeric<P, OUT>, ConversionError> {
        narrowest!(self, rhs, mode, checked_mul_to, OUT)
    }
    /// The aligned numerator always fits in a signed native intermediate.
    pub(super) const SMALL_FMA: bool = P <= 19 && S >= 0 && S <= 18;
    /// At most 10^38 + 10^37 in magnitude, strictly below i128::MAX.
    /// Check precision after cancellation and rounding, never on either term.
    #[inline]
    pub(super) const fn small_fma(
        self,
        b: Self,
        c: Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        let d = 10u64.pow(S as u32);
        let n = self.compact() * b.compact() + c.compact() * d as i128;
        // A 19-digit column needs nine bytes even for small prices. Use
        // the actual aligned magnitude to select the division width.
        let a = n.unsigned_abs();
        let rounded = if a <= u64::MAX as u128 {
            let a = a as u64;
            crate::midpoint::round_parts((a / d) as u128, (a % d) as u128, d as u128, n < 0, mode)
        } else {
            crate::midpoint::rounded_div(a, d as u128, n < 0, mode)
        };
        let Some(m) = rounded else {
            return Err(ConversionError::Range);
        };
        // Division by a positive integer cannot increase the input magnitude.
        Self::from_i128(if n < 0 { -(m as i128) } else { m as i128 })
    }
    /// Apply the precision check only to the final fused result.
    ///
    /// # Errors
    ///
    /// Rejects overflow.
    #[inline]
    pub const fn checked_mul_add(
        self,
        b: Self,
        c: Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        if Self::SMALL_FMA {
            return self.small_fma(b, c, mode);
        }
        if P <= 38 {
            return match self
                .fixed128()
                .checked_mul_add(b.fixed128(), c.fixed128(), mode)
            {
                Ok(z) => Self::from_i128(z.raw()),
                Err(e) => Err(e),
            };
        }
        match self
            .into_fixed()
            .checked_mul_add(b.into_fixed(), c.into_fixed(), mode)
        {
            Ok(z) => Self::checked(z),
            Err(e) => Err(e),
        }
    }
    /// Round the quotient at scale S.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor or overflow.
    #[inline]
    pub const fn checked_div(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        self.checked_div_to(b, mode)
    }
    /// Divide and round once to the output scale.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor and overflow of the final coefficient.
    #[inline]
    pub const fn checked_div_to<const B: i16, const OUT: i16>(
        self,
        rhs: Numeric<P, B>,
        mode: Rounding,
    ) -> Result<Numeric<P, OUT>, ConversionError> {
        narrowest!(self, rhs, mode, checked_div_to, OUT)
    }
    /// Signed remainder.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor.
    pub fn checked_rem(self, b: Self) -> Result<Self, ConversionError> {
        if P <= 38 {
            return Self::from_i128(self.fixed128().checked_rem(b.fixed128())?.raw());
        }
        // The remainder magnitude cannot exceed that of the dividend.
        Ok(Self::pack(
            self.into_fixed().checked_rem(b.into_fixed())?.raw(),
        ))
    }
    #[cfg(feature = "alloc")]
    /// Round an arbitrary decimal to this precision and scale.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs and overflow.
    pub fn round_from(x: &Decimal, mode: Rounding) -> Result<Self, ConversionError> {
        Self::checked(Fixed256::round_from(x, mode)?)
    }
}
impl<const P: i16, const S: i16> Default for Numeric<P, S>
where
    (): NumericPrecision<P>,
{
    fn default() -> Self {
        Self::ZERO
    }
}
impl<const P: i16, const S: i16> FromStr for Numeric<P, S>
where
    (): NumericPrecision<P>,
{
    type Err = ConversionError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::parse_exact(s)
    }
}
impl<const P: i16, const S: i16> fmt::Display for Numeric<P, S>
where
    (): NumericPrecision<P>,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.into_fixed().fmt(f)
    }
}
#[cfg(feature = "alloc")]
impl<const P: i16, const S: i16> From<Numeric<P, S>> for Decimal
where
    (): NumericPrecision<P>,
{
    fn from(x: Numeric<P, S>) -> Self {
        x.into_fixed().into()
    }
}
#[cfg(feature = "alloc")]
impl<const P: i16, const S: i16> TryFrom<&Decimal> for Numeric<P, S>
where
    (): NumericPrecision<P>,
{
    type Error = ConversionError;
    fn try_from(x: &Decimal) -> Result<Self, Self::Error> {
        Self::checked(Fixed256::try_from(x)?)
    }
}

/// Compare the production precision check with signed bounds at the
/// largest precision, including coefficients with all 256 bits occupied.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(33)]
fn numeric_bounds() {
    type N = Numeric<76, 2>;
    let words: [u64; 4] = kani::any();
    let x = Fixed256::from_raw(words);
    let accepted = N::from_raw(words);
    assert_eq!(
        accepted.is_ok(),
        x >= N::MIN.into_fixed() && x <= N::MAX.into_fixed()
    );
    if let Ok(v) = accepted {
        assert_eq!(v.raw(), words);
        assert!(v.checked_neg().is_ok());
    }
}

/// Prove that packing followed by reading the signed raw words is exactly
/// truncation and sign extension at each of the 32 possible byte widths.
/// This checks even bit patterns outside the public decimal bounds.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(33)]
fn numeric_sign_extension() {
    let words: [u64; 4] = kani::any();
    macro_rules! verify {
        ($($p:literal),+ $(,)?) => {$({
            type N = Numeric<$p, -2>;
            let shift = 256 - size_of::<N>() * 8;
            let expected = U256::from_limbs(words).wrapping_shl(shift).arithmetic_shr(shift);
            let x = N::pack(words);
            assert_eq!(x.raw(), expected.into_limbs());
            assert_eq!(x.is_sign_negative(), expected.bit(255));
        })+};
    }
    verify!(
        1, 3, 5, 7, 10, 12, 15, 17, 19, 22, 24, 27, 29, 32, 34, 36, 39, 41, 44, 46, 48, 51, 53, 56,
        58, 60, 63, 65, 68, 70, 72, 75,
    );
}

/// Compare the compact arithmetic path with signed arithmetic at the
/// largest compact precision, where even a native addition can overflow.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(33)]
fn numeric_compact_arithmetic() {
    type N = Numeric<38, 4>;
    let (a, b): (i128, i128) = kani::any();
    let reference = |n: Option<i128>| {
        n.filter(|x| x.unsigned_abs() < 10u128.pow(38))
            .map(|x| Fixed256::<4>::from_i128(x).raw())
            .ok_or(ConversionError::Range)
    };
    assert_eq!(N::from_i128(a).map(N::raw), reference(Some(a)));
    if let (Ok(x), Ok(y)) = (N::from_i128(a), N::from_i128(b)) {
        assert_eq!(x.checked_add(y).map(N::raw), reference(a.checked_add(b)));
        assert_eq!(x.checked_sub(y).map(N::raw), reference(a.checked_sub(b)));
        assert_eq!(x.checked_neg().map(N::raw), reference(a.checked_neg()));
    }
}

/// Compare the compact and wide round-result gates at representative
/// signed byte widths. Include i128::MIN and out-of-precision results.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(33)]
fn numeric_kernel_boundary() {
    let (a, b): (i128, i128) = kani::any();
    macro_rules! check {
        ($p:literal) => {{
            type N = Numeric<$p, 2>;
            let x = N::from_i128(a);
            assert_eq!(x, N::checked(Fixed256::from_i128(a)));
            if let (Ok(x), Ok(y)) = (x, N::from_i128(b)) {
                assert_eq!(x.fixed128().raw(), a);
                assert_eq!(x.cmp(&y), a.cmp(&b));
                assert_eq!(x.cmp_abs(y), a.unsigned_abs().cmp(&b.unsigned_abs()));
            }
        }};
    }
    check!(1);
    check!(9);
    check!(18);
    check!(19);
    check!(38);
}
