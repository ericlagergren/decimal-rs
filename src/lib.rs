//! Decimal arithmetic for money, databases and measurements.
//!
//! # Choosing a type
//!
//! | For | Use |
//! | --- | --- |
//! | Money, with a fixed number of decimal places | [`Fixed64`] or [`Fixed128`] |
//! | A SQL `NUMERIC(P, S)` column | [`Numeric`] |
//! | Rates and measurements, with ordinary operators | [`d128`] or [`d64`] |
//! | Any number of digits | `Decimal`, with the `alloc` feature |
//! | Values of different scales, or .NET interoperability | [`DotNetDecimal`] |
//!
//! [`Fixed32`], [`Fixed96`], [`Fixed256`], [`d32`], [`d96`] and [`d256`] are
//! other sizes of the same types. [`Compact64`], [`Scaled96`], [`Scaled128`]
//! and [`Scaled256`] store the scale with each value. [`Dpd32`], [`Dpd64`],
//! [`Dpd96`], [`Dpd128`] and [`Dpd256`] use the other IEEE 754 encoding.
//!
//! # Example
//!
//! ```
//! use decimal::{Fixed64, Rounding, dec};
//!
//! type Cents = Fixed64<2>;
//! const TAX: Fixed64<4> = dec!(0.0825 as Fixed64<4>);
//!
//! let price: Cents = "59.97".parse()?;
//! let tax: Cents = price.checked_mul_to(TAX, Rounding::HalfUp)?;
//! assert_eq!(price.checked_add(tax)?.to_string(), "64.92");
//! # Ok::<(), decimal::ConversionError>(())
//! ```
//!
//! # Finding your way around
//!
//! - Convert between types with [`DecimalConvert`].
//! - Write generic code with [`DecimalMath`] or one of the smaller traits.
//! - Total many values without rounding each one with [`ExactSum`] and
//!   [`ExactDot`].
//! - Hold exact fractions such as 1/3 with [`Rational64`].
//! - Process slices with [`batch`].
//!
//! The default build uses only `core` and never allocates. The [reference]
//! lists the Cargo features, data formats, accuracy and limits.
//!
//! [reference]: https://github.com/ericlagergren/decimal-rs/blob/main/SUPPORT.md
#![cfg_attr(feature = "alloc", doc = include_str!("arbitrary.md"))]
#![cfg_attr(not(any(feature = "std", test)), no_std)]
#![deny(
    clippy::indexing_slicing,
    clippy::missing_const_for_fn,
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::unreachable
)]
#![cfg_attr(not(any(feature = "std", test)), deny(clippy::std_instead_of_core))]

#[cfg(feature = "alloc")]
extern crate alloc;

#[doc(hidden)]
#[path = "dec.rs"]
pub mod __dec;
pub mod batch;
mod bounded;
mod cancel;
mod capabilities;
mod const_convert;
mod decompose;
mod elementary;
mod elementary_round;
mod errors;
mod fraction;
mod fused;
mod gda;
mod grouping;
mod inherent;
mod inspect;
mod integer;
mod integrations;
mod interchange;
mod interchange_context;
mod interval;
mod limbs;
mod literal;
mod polynomial;
mod primitive;
mod roots;

#[cfg(feature = "alloc")]
mod arithmetic;
pub mod bid;
#[cfg(feature = "alloc")]
mod coeff;
#[cfg(feature = "alloc")]
mod context;
#[cfg(feature = "alloc")]
mod convert;
pub mod dpd;
#[cfg(feature = "alloc")]
mod expression;
pub mod fixed;
#[cfg(feature = "serde_json")]
pub mod json_number;
#[cfg(feature = "alloc")]
mod logical;
#[cfg(feature = "alloc")]
mod math;
mod midpoint;
mod number;
mod operators;
mod order;
#[cfg(feature = "alloc")]
mod quad;
#[cfg(feature = "serde")]
mod serialization;
#[cfg(feature = "serde")]
pub use serialization::deserialize_exact;
mod radicals;
mod rational;
mod reduction;
mod round;
#[cfg(feature = "alloc")]
mod series;
#[cfg(target_arch = "x86_64")]
mod simd;
#[cfg(feature = "alloc")]
mod simplified;
mod spacing;
mod status;
#[cfg(feature = "alloc")]
mod text;

#[cfg(feature = "alloc")]
use core::{cmp::Ordering, ops};

/// Short name for [`Bid32`].
pub use Bid32 as d32;
/// Short name for [`Bid64`].
pub use Bid64 as d64;
/// Short name for [`Bid96`].
pub use Bid96 as d96;
/// Short name for [`Bid128`].
pub use Bid128 as d128;
/// Short name for [`Bid256`].
pub use Bid256 as d256;
#[cfg(feature = "alloc")]
pub use arithmetic::destination::{DecimalBuffer, DecimalDestination};
#[doc(inline)]
pub use bid::{Bid32, Bid64, Bid96, Bid128, Bid256};
pub use capabilities::{
    DecimalClassify, DecimalEncoding, DecimalFixed, DecimalFloat, DecimalInterchange, DecimalRound,
};
#[cfg(feature = "alloc")]
use coeff::Coeff::{self, Small};
#[cfg(feature = "alloc")]
pub use coeff::uint::{CoefficientLimbs, DecimalUint};
pub use const_convert::ConstOperand;
#[cfg(feature = "alloc")]
pub use context::{Context, InvalidContext};
#[cfg(feature = "alloc")]
pub use convert::Parts;
pub use decompose::DecimalDecompose;
#[doc(inline)]
pub use dpd::{Dpd, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256};
#[cfg(feature = "alloc")]
pub use errors::ExactDivisionError;
pub use errors::{ConversionError, ParseError};
#[cfg(feature = "alloc")]
pub use expression::{EvalInputs, Expression};
pub use fixed::{
    AllocationWeight, ArrowDecimal, ByteOrder, Compact64, DotNetDecimal, EvenShares, Fixed32,
    Fixed64, Fixed96, Fixed128, Fixed256, Numeric, NumericPrecision, PackedDecimal, ParquetDecimal,
    ParquetStorage, PostgresNumeric, Scaled96, Scaled128, Scaled256, read_cbor_decimal,
    write_cbor_decimal,
};
pub use fraction::{ContinuedFraction, Convergents, DecimalFraction};
pub use fused::DecimalFused;
pub use grouping::{Grouped, Grouping};
pub use inspect::{DecimalInspect, Digits};
pub use integer::DecimalDivRem;
pub use interchange::{Bits96, Bits256, DecimalExpRound, DecimalHyperbolicRound, DecimalTrigRound};
pub use interchange_context::InterchangeContext;
pub use interval::{Interval, IntervalEndpoint};
pub use midpoint::Rounding;
#[cfg(feature = "alloc")]
pub use num_bigint::{BigInt, BigUint};
pub use number::{
    DecimalArithmetic, DecimalConvert, DecimalExp, DecimalHyperbolic, DecimalMath, DecimalOperand,
    DecimalRoots, DecimalSpecial, DecimalTrig,
};
pub use polynomial::DecimalPolynomial;
#[cfg(feature = "alloc")]
pub use rational::Rational;
pub use rational::{
    Rational32, Rational64, Rational128, Rational256, RationalContext, RationalRounding,
};
pub use reduction::{
    DecimalInterpolate, DecimalMean, DecimalMoments, DecimalNorm, DecimalQuadrature,
    DecimalWeightedMean, ExactCovariance, ExactVariance, LinearTable, Population, Quadrature,
    SparseDot, SparseSum,
};
pub use roots::{DecimalPolynomialRoot, RootBracket, RootStop};
#[cfg(feature = "alloc")]
pub use series::{Factors, Term};
#[cfg(feature = "alloc")]
pub use simplified::Simplified;
pub use spacing::{DecimalSpacing, Ulps};
pub use status::Status;

#[doc(inline)]
pub use crate::interchange::{Accumulate, BorrowedDot, BorrowedSum, ExactDot, ExactSum};

/// Commonly used decimal types and context settings.
pub mod prelude {
    pub use crate::{
        Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalArithmetic,
        DecimalClassify, DecimalConvert, DecimalDecompose, DecimalDivRem, DecimalEncoding,
        DecimalExp, DecimalExpRound, DecimalFixed, DecimalFloat, DecimalFraction, DecimalFused,
        DecimalHyperbolic, DecimalHyperbolicRound, DecimalInspect, DecimalInterchange,
        DecimalInterpolate, DecimalMath, DecimalMean, DecimalMoments, DecimalNorm, DecimalOperand,
        DecimalPolynomial, DecimalPolynomialRoot, DecimalQuadrature, DecimalRoots, DecimalRound,
        DecimalSpacing, DecimalSpecial, DecimalTrig, DecimalTrigRound, DecimalWeightedMean, Digits,
        DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128,
        Fixed256, InterchangeContext, Interval, IntervalEndpoint, Numeric, NumericPrecision,
        Population, Rounding, Scaled96, Scaled128, Scaled256, Status, Ulps, d32, d64, d96, d128,
        d256, dec,
    };
    #[cfg(feature = "alloc")]
    pub use crate::{Context, Decimal};
}

#[cfg(feature = "alloc")]
/// Maximum absolute adjusted exponent for configurable contexts.
pub const MAX_EXPONENT: i64 = 999_999_999_999_999_999;

#[cfg(feature = "alloc")]
/// Precision limit for [`Context::new`] and [`Context::UNLIMITED`], in decimal digits.
pub const MAX_PRECISION: usize = 10_000_000;

/// Classification of the coefficient and exponent fields.
#[derive(Copy, Clone, Debug, Eq, PartialEq, Ord, PartialOrd)]
enum Kind {
    /// A signed coefficient and decimal exponent.
    Finite,
    /// Signed infinity.
    Infinite,
    /// Quiet NaN with optional diagnostic digits.
    Quiet,
    /// NaN that signals invalid operation when consumed by arithmetic.
    Signaling,
}

#[cfg(feature = "alloc")]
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
/// use decimal::{Context, Decimal};
///
/// let x: Decimal = "1e9999999".parse()?;
/// // The operator would return ten million digits.
/// let sum = Context::DEFAULT.add(&x, &Decimal::ONE);
/// assert_eq!(sum.precision(), 16);
/// # Ok::<(), decimal::ParseError>(())
/// ```
///
/// # Examples
///
/// ```
/// use decimal::Decimal;
///
/// let x: Decimal = "1.00".parse()?;
/// let y = Decimal::ONE;
/// assert_eq!(x, y);
/// assert!(!x.same_quantum(&y));
/// assert_eq!(x.mantissa(), Some(100));
/// assert_eq!(x.exponent(), -2);
/// assert_eq!(x.adjusted(), 0);
/// # Ok::<(), decimal::ParseError>(())
/// ```
#[derive(Clone, Debug)]
#[must_use]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct Decimal {
    /// Magnitude of a finite value or the diagnostic digits of a NaN.
    coeff: Coeff,
    /// Unbiased power of ten, zero for nonfinite values.
    exp: i64,
    /// Sign bit, retained even for zero and NaNs.
    neg: bool,
    /// Determines how to interpret the coefficient and exponent.
    kind: Kind,
}

#[cfg(feature = "alloc")]
impl Default for Decimal {
    fn default() -> Self {
        Self::ZERO
    }
}

#[cfg(feature = "alloc")]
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
    const fn raw(neg: bool, coeff: Coeff, exp: i64) -> Self {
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
    /// use decimal::Decimal;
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
    fn cmp_mag(&self, b: &Self) -> Ordering {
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

#[cfg(feature = "alloc")]
impl PartialEq for Decimal {
    fn eq(&self, b: &Self) -> bool {
        self.partial_cmp(b) == Some(Ordering::Equal)
    }
}

#[cfg(feature = "alloc")]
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

#[cfg(feature = "alloc")]
impl ops::Neg for Decimal {
    type Output = Self;

    fn neg(mut self) -> Self {
        self.neg = !self.neg;
        self
    }
}

#[cfg(feature = "alloc")]
impl ops::Neg for &Decimal {
    type Output = Decimal;

    fn neg(self) -> Decimal {
        -self.clone()
    }
}

// Keep the README examples executable without duplicating the crate docs.
#[cfg(all(doctest, feature = "alloc"))]
#[doc = include_str!("../README.md")]
mod readme {}

// The support matrix includes a fixed-only example.
#[cfg(doctest)]
#[doc = include_str!("../SUPPORT.md")]
mod support {}

#[cfg(kani)]
mod proofs;
