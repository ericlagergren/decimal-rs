//! Storage and operations for the allocation-backed decimal float.
//!
//! A Decimal owns its sign, exponent and coefficient. Context owns precision,
//! rounding and accumulated conditions. Keep these separate when adding an
//! operation so the same input can be reused under different policies.
//! The arithmetic module also supplies reusable destinations. Conversion
//! and text handle exchange with other representations. Expression binds
//! ordinary operators to a scoped context.

use core::{cmp::Ordering, ops};

use crate::{BigUint, Coeff, ConversionError, Kind, Small};

pub(crate) mod arithmetic;
pub(crate) mod context;
pub(crate) mod convert;
pub(crate) mod expression;
pub(crate) mod logical;
pub(crate) mod quad;
pub(crate) mod series;
pub(crate) mod simplified;
pub(crate) mod text;

pub use self::context::{Context, InvalidContext};

/// Maximum absolute adjusted exponent for configurable contexts.
pub const MAX_EXPONENT: i64 = 999_999_999_999_999_999;

/// Maximum precision for [`Context::new`] and [`Context::UNLIMITED`], in digits.
/// Also bounds conversions and binary serialization of [`Decimal`].
pub const MAX_PRECISION: usize = 10_000_000;

/// An arbitrary-precision decimal floating-point number.
///
/// A finite value represents `(-1)^sign × coefficient × 10^exponent`.
/// The sign is stored separately, so zero can be negative.
/// The coefficient of a NaN holds its diagnostic digits.
///
/// Numerical equality ignores trailing zeros. Use [`Self::same_quantum`]
/// to compare exponents or [`Self::total_cmp`] to order representations,
/// including NaNs.
///
/// # Untrusted input
///
/// A few characters can stand for a very long number. The operators `+`,
/// `-`, `*` and `%` and methods such as [`Self::to_bigint`] and
/// [`Self::to_ratio`] are exact, so they can expand `1e9999999` to
/// [`MAX_PRECISION`] digits. Check [`Self::adjusted`] and
/// [`Self::exponent`] of values from outside first, or use a [`Context`],
/// whose rounded operations follow its precision instead.
///
/// ```
/// use numkit::{Context, Decimal};
///
/// let x: Decimal = "1e9999999".parse()?;
/// // The operator would return ten million digits.
/// let sum = Context::DEFAULT.add(&x, &Decimal::ONE);
/// assert_eq!(sum.precision(), 16);
/// # Ok::<(), numkit::ParseError>(())
/// ```
///
/// # Examples
///
/// ```
/// use numkit::Decimal;
///
/// let x: Decimal = "1.00".parse()?;
/// let y = Decimal::ONE;
/// assert_eq!(x, y);
/// assert!(!x.same_quantum(&y));
/// assert_eq!(x.mantissa(), Some(100));
/// assert_eq!(x.exponent(), -2);
/// assert_eq!(x.adjusted(), 0);
/// # Ok::<(), numkit::ParseError>(())
/// ```
#[derive(Clone, Debug)]
#[must_use]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct Decimal {
    /// Magnitude of a finite value or the diagnostic digits of a NaN.
    pub(crate) coeff: Coeff,
    /// Unbiased power of ten, zero for nonfinite values.
    pub(crate) exp: i64,
    /// Sign bit, retained even for zero and NaNs.
    pub(crate) neg: bool,
    /// Determines how to interpret the coefficient and exponent.
    pub(crate) kind: Kind,
}

impl Default for Decimal {
    fn default() -> Self {
        Self::ZERO
    }
}

impl Decimal {
    /// Positive zero with exponent zero.
    pub const ZERO: Self = Self::raw(false, Small(0), 0);

    /// Positive one.
    pub const ONE: Self = Self::raw(false, Small(1), 0);

    /// Positive infinity.
    pub const INFINITY: Self = Self {
        kind: Kind::Infinite,
        neg: false,
        exp: 0,
        coeff: Small(0),
    };

    /// Negative infinity.
    pub const NEG_INFINITY: Self = Self::INFINITY.with_sign(true);

    /// Quiet NaN without diagnostic digits.
    pub const NAN: Self = Self {
        kind: Kind::Quiet,
        neg: false,
        exp: 0,
        coeff: Small(0),
    };

    /// Signaling NaN without diagnostic digits.
    pub const SNAN: Self = Self {
        kind: Kind::Signaling,
        neg: false,
        exp: 0,
        coeff: Small(0),
    };

    /// Construct a finite value from validated fields, without rounding.
    pub(crate) const fn raw(neg: bool, coeff: Coeff, exp: i64) -> Self {
        Self {
            neg,
            coeff,
            exp,
            kind: Kind::Finite,
        }
    }

    /// Constructs `value × 10^(-scale)` exactly.
    ///
    /// A positive scale counts fractional places. A negative scale
    /// appends zeros to the integer part.
    ///
    /// ```
    /// use numkit::Decimal;
    ///
    /// assert_eq!(Decimal::new(1230, 2).to_string(), "12.30");
    /// assert_eq!(Decimal::new(12, -2), Decimal::from(1200));
    /// ```
    pub const fn new(value: i128, scale: i32) -> Self {
        Self::raw(value < 0, Small(value.unsigned_abs()), -(scale as i64))
    }

    /// Constructs a finite value, preserving negative zero.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the absolute exponent exceeds
    /// [`MAX_EXPONENT`] plus [`MAX_PRECISION`].
    pub fn from_parts(
        negative: bool,
        coefficient: BigUint,
        exponent: i64,
    ) -> Result<Self, ConversionError> {
        Self::check_exponent(exponent)?;
        Ok(Self::raw(negative, coefficient.into(), exponent))
    }

    /// Convert the unsigned coefficient or NaN payload to a binary integer.
    /// Use [`Self::coefficient_limbs`] for a view without conversion.
    pub fn coefficient(&self) -> BigUint {
        self.coeff.big()
    }

    /// Returns the inline coefficient when it fits.
    pub const fn mantissa(&self) -> Option<u128> {
        match self.coeff {
            Small(n) if self.is_finite() => Some(n),
            _ => None,
        }
    }

    /// Returns the unsigned diagnostic digits for a NaN.
    pub fn payload(&self) -> Option<BigUint> {
        self.is_nan().then(|| self.coefficient())
    }

    /// Base-ten exponent, or zero for special values.
    pub const fn exponent(&self) -> i64 {
        self.exp
    }

    /// Negative of the exponent.
    pub const fn scale(&self) -> i64 {
        -self.exp
    }

    /// Number of coefficient digits, including trailing zeros.
    pub const fn precision(&self) -> usize {
        self.coeff.digits()
    }

    /// Exponent of the most significant digit.
    pub const fn adjusted(&self) -> i64 {
        self.exp + self.precision() as i64 - 1
    }

    /// Tests the sign bit, including for zero and NaNs.
    pub const fn is_sign_negative(&self) -> bool {
        self.neg
    }

    /// Tests for a finite value.
    pub const fn is_finite(&self) -> bool {
        matches!(self.kind, Kind::Finite)
    }

    /// Tests for either infinity.
    pub const fn is_infinite(&self) -> bool {
        matches!(self.kind, Kind::Infinite)
    }

    /// Tests for either kind of NaN.
    pub const fn is_nan(&self) -> bool {
        matches!(self.kind, Kind::Quiet | Kind::Signaling)
    }

    /// Tests for a signaling NaN.
    pub const fn is_signaling(&self) -> bool {
        matches!(self.kind, Kind::Signaling)
    }

    /// Tests for either sign of zero.
    pub const fn is_zero(&self) -> bool {
        self.is_finite() && matches!(self.coeff, Small(0))
    }

    /// Tests whether the value is finite and integral.
    pub fn is_integer(&self) -> bool {
        self.is_finite() && (self.exp >= 0 || !self.coeff.discard(-self.exp, false).1)
    }

    /// Returns the magnitude, preserving NaN signaling state.
    pub fn abs(&self) -> Self {
        self.clone().with_sign(false)
    }

    /// Returns a copy with the sign bit of `other`.
    pub fn copy_sign(&self, other: &Self) -> Self {
        self.clone().with_sign(other.neg)
    }

    /// Replaces the sign bit.
    pub const fn with_sign(mut self, negative: bool) -> Self {
        self.neg = negative;
        self
    }

    /// Checks exponent equality. All NaNs share a quantum, as do both infinities.
    pub const fn same_quantum(&self, b: &Self) -> bool {
        match self.kind {
            Kind::Finite => b.is_finite() && self.exp == b.exp,
            Kind::Infinite => b.is_infinite(),
            Kind::Quiet | Kind::Signaling => b.is_nan(),
        }
    }

    /// Compare absolute values of two non-NaN operands.
    pub(crate) fn cmp_mag(&self, b: &Self) -> Ordering {
        if self.is_infinite() || b.is_infinite() {
            return self.is_infinite().cmp(&b.is_infinite());
        }
        if self.is_zero() || b.is_zero() {
            return b.is_zero().cmp(&self.is_zero());
        }
        if self.exp == b.exp {
            return self.coeff.cmp(&b.coeff);
        }
        self.adjusted().cmp(&b.adjusted()).then_with(|| {
            let e = self.exp.min(b.exp);
            self.coeff
                .scale((self.exp - e) as usize)
                .cmp(&b.coeff.scale((b.exp - e) as usize))
        })
    }

    /// Total order, distinguishing sign, quantum, NaN kind and payload.
    pub fn total_cmp(&self, b: &Self) -> Ordering {
        if self.neg != b.neg {
            return b.neg.cmp(&self.neg);
        }
        let ord = self.total_cmp_abs(b);
        if self.neg { ord.reverse() } else { ord }
    }

    /// Total ordering of magnitudes.
    pub fn total_cmp_abs(&self, b: &Self) -> Ordering {
        match (self.is_nan(), b.is_nan()) {
            (true, true) => b.kind.cmp(&self.kind).then(self.coeff.cmp(&b.coeff)),
            (false, false) => self.cmp_mag(b).then(self.exp.cmp(&b.exp)),
            (a, b) => a.cmp(&b),
        }
    }
}

impl PartialEq for Decimal {
    fn eq(&self, b: &Self) -> bool {
        self.partial_cmp(b) == Some(Ordering::Equal)
    }
}

impl PartialOrd for Decimal {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        if self.is_nan() || b.is_nan() {
            return None;
        }
        if self.neg != b.neg && !(self.is_zero() && b.is_zero()) {
            return Some(b.neg.cmp(&self.neg));
        }
        let c = self.cmp_mag(b);
        Some(if self.neg { c.reverse() } else { c })
    }
}

impl ops::Neg for Decimal {
    type Output = Self;

    fn neg(mut self) -> Self {
        self.neg = !self.neg;
        self
    }
}

impl ops::Neg for &Decimal {
    type Output = Decimal;

    fn neg(self) -> Decimal {
        -self.clone()
    }
}
