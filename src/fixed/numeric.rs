//! Fixed decimals with a declared decimal precision.
use core::{cmp::Ordering, fmt, str::FromStr};

use super::Fixed256;
#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{
    ConversionError, DecimalRound, Rounding,
    bounded::{POWERS, Value, Wide},
};

/// A signed coefficient with at most `P` decimal digits and scale `S`.
///
/// Precision is checked after rounding. Parsing is exact. The range is
/// symmetric, from `-(10^P - 1)` through `10^P - 1` in units of `10^-S`.
/// Negative scales and scales greater than precision are allowed.
/// Each value uses the same 32 bytes as [`Fixed256`]. Constructing a value
/// requires a compile-time precision in `1..=76`.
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
#[derive(Clone, Copy, Debug, Eq, PartialEq, Ord, PartialOrd, Hash)]
#[repr(transparent)]
pub struct Numeric<const P: i16, const S: i16>(Fixed256<S>);

impl<const P: i16, const S: i16> Numeric<P, S> {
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
        Self(Fixed256::from_raw([a, b, c, d]))
    };
    /// Smallest negative value at the declared scale.
    pub const MIN: Self = {
        let [a, b, c, d, ..] = Wide::ONE.wrapping_sub(Self::LIMIT).into_limbs();
        Self(Fixed256::from_raw([a, b, c, d]))
    };
    /// Zero at the declared scale.
    pub const ZERO: Self = {
        let _ = Self::PRECISION;
        Self(Fixed256::ZERO)
    };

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
        Self::checked(Fixed256::from_i128(n))
    }
    /// The coefficient in little-endian two's-complement words.
    pub const fn raw(self) -> [u64; 4] {
        self.0.raw()
    }
    /// Sign of the coefficient.
    pub const fn is_sign_negative(self) -> bool {
        self.0.is_sign_negative()
    }
    /// Unconstrained fixed-point representation.
    pub const fn into_fixed(self) -> Fixed256<S> {
        self.0
    }
    /// Full-width input to generic arithmetic.
    pub(crate) const fn fields(self) -> Value {
        self.0.fields()
    }
    /// Input to mixed-scale arithmetic.
    pub(super) const fn mixed_term(self) -> Value {
        self.fields()
    }
    /// Both operands have the same scale.
    pub(crate) fn cmp_abs(self, b: Self) -> Ordering {
        self.fields().m.cmp(&b.fields().m)
    }
    /// All result paths converge on the same post-rounding check.
    const fn checked(x: Fixed256<S>) -> Result<Self, ConversionError> {
        if crate::bounded::greater(Self::LIMIT, x.fields().m) {
            Ok(Self(x))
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
    pub fn checked_neg(self) -> Result<Self, ConversionError> {
        Self::checked(self.0.checked_neg()?)
    }
    /// Exact sum.
    ///
    /// # Errors
    ///
    /// Rejects overflow.
    pub fn checked_add(self, b: Self) -> Result<Self, ConversionError> {
        Self::checked(self.0.checked_add(b.0)?)
    }
    /// Exact difference.
    ///
    /// # Errors
    ///
    /// Rejects overflow.
    pub fn checked_sub(self, b: Self) -> Result<Self, ConversionError> {
        Self::checked(self.0.checked_sub(b.0)?)
    }
    /// Round a product at scale S.
    ///
    /// # Errors
    ///
    /// Rejects overflow.
    pub fn checked_mul(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        Self::checked(self.0.checked_mul(b.0, mode)?)
    }
    /// Apply the precision check only to the final fused result.
    ///
    /// # Errors
    ///
    /// Rejects overflow.
    pub fn checked_mul_add(
        self,
        b: Self,
        c: Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        Self::checked(self.0.checked_mul_add(b.0, c.0, mode)?)
    }
    /// Round the quotient at scale S.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor or overflow.
    pub fn checked_div(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        Self::checked(self.0.checked_div(b.0, mode)?)
    }
    /// Signed remainder.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor.
    pub fn checked_rem(self, b: Self) -> Result<Self, ConversionError> {
        Self::checked(self.0.checked_rem(b.0)?)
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
impl<const P: i16, const S: i16> DecimalRound for Numeric<P, S> {
    fn try_scaleb(&self, power: i32, mode: Rounding) -> Result<Self, ConversionError> {
        Self::checked(self.0.try_scaleb(power, mode)?)
    }
    fn try_quantize(&self, scale: i64, mode: Rounding) -> Result<Self, ConversionError> {
        Self::checked(self.0.try_quantize(scale, mode)?)
    }
    fn try_round_to_int(&self, mode: Rounding) -> Result<Self, ConversionError> {
        Self::checked(self.0.try_round_to_int(mode)?)
    }
}
impl<const P: i16, const S: i16> Default for Numeric<P, S> {
    fn default() -> Self {
        Self::ZERO
    }
}
impl<const P: i16, const S: i16> FromStr for Numeric<P, S> {
    type Err = ConversionError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::checked(s.parse()?)
    }
}
impl<const P: i16, const S: i16> fmt::Display for Numeric<P, S> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
#[cfg(feature = "alloc")]
impl<const P: i16, const S: i16> From<Numeric<P, S>> for Decimal {
    fn from(x: Numeric<P, S>) -> Self {
        x.0.into()
    }
}
#[cfg(feature = "alloc")]
impl<const P: i16, const S: i16> TryFrom<&Decimal> for Numeric<P, S> {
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
