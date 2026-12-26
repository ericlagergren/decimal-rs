//! Decimal and rational arithmetic with explicit control over rounding.
//!
//! # First calculation
//!
//! A scale counts places after the decimal point. At scale two, 1.25 divided
//! by two lies exactly halfway between 0.62 and 0.63. Choose a tie rule at
//! the point where the result goes back into storage.
//!
//! ```
//! use numkit::{Fixed64, Rounding, dec};
//!
//! type Cents = Fixed64<2>;
//! let amount = dec!(1.25 as Cents);
//! let two = dec!(2 as Cents);
//! assert_eq!(amount.checked_div(two, Rounding::HalfEven)?.raw(), 62);
//! assert_eq!(amount.checked_div(two, Rounding::HalfUp)?.raw(), 63);
//! # Ok::<(), numkit::ConversionError>(())
//! ```
//!
//! # Choose a representation
//!
//! - [Fixed point](fixed) keeps the scale in the type ([`Fixed64`],
//!   [`Numeric`]) or in each value ([`Scaled128`], [`DotNetDecimal`]).
//!   Checked operations report failure through [`ConversionError`].
//! - [BID](bid) and [DPD](dpd) store decimal floating-point numbers.
//!   [`d64`] and [`d128`] have 16 and 34 significant digits respectively.
//!   Operators round to nearest, ties to even. Use [`InterchangeContext`]
//!   to change direction or collect [`Status`] flags.
//! - [`Rational64`] keeps a fraction such as 1/3 exact. Use
//!   [`RationalContext`] when an approximation must fit a bit budget.
//! - [`Interval`] tracks lower and upper bounds. [`Ball`] stores a center
//!   and radius. [`Dual`] carries a derivative and [`Complex`] an imaginary part.
//!
//! # Work across types
//!
//! Use [`dec!`] for exact constants and [`DecimalConvert`] to choose whether
//! a conversion may round. Exact conversion preserves numerical value.
//! For input where trailing zeros also matter, use [`Bid64::parse_quantum`]
//! or its counterpart on the destination type.
//!
//! ```
//! use numkit::{ConversionError, DecimalConvert, Fixed64, Rounding, d64, dec};
//!
//! let x = dec!(2.375 as d64);
//! type Cents = Fixed64<2>;
//! assert_eq!(Cents::try_from_exact(&x), Err(ConversionError::Inexact));
//! assert_eq!(Cents::try_from_rounded(&x, Rounding::HalfEven)?.raw(), 238);
//! # Ok::<(), ConversionError>(())
//! ```
//!
//! For generic code, start with the smallest trait your algorithm needs,
//! such as [`DecimalArithmetic`] or [`DecimalRoots`]. [`DecimalMath`] combines
//! the common operations. See [`prelude`] for imports, [`batch`] for columns
//! and [`ExactDot`] for products that should round only after summation.
//! For sortable floating-point keys, choose numerical equality with [`Finite`]
//! or representation order with [`Total`].
//!
//! # Features
//!
//! The default build uses `core`. Enable `alloc` for arbitrary precision
//! and `std` for standard library support including `alloc`. The `serde`
//! feature uses decimal strings in human-readable formats. Enable `serde_json`
//! for unquoted JSON numbers. The [feature guide](https://github.com/ericlagergren/numkit/blob/main/SUPPORT.md#cargo-features)
//! covers drivers, testing, random sampling and storage options.
//!
//! Transcendental functions use guard digits. See the
//! [verification notes](https://github.com/ericlagergren/numkit/blob/main/VERIFICATION.md)
//! for the limits of the rounding checks.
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
mod ball;
pub mod batch;
mod bounded;
mod cancel;
mod elementary;
mod errors;
mod fraction;
mod grouping;
mod integrations;
mod interchange;
mod interval;
mod limbs;
mod literal;
mod ordered;
mod pairs;
mod polynomial;
mod roots;

pub mod bid;
#[cfg(feature = "alloc")]
mod coeff;
#[cfg(feature = "alloc")]
mod decimal;
pub mod dpd;
pub mod fixed;
#[cfg(feature = "serde_json")]
pub mod json_number;
#[cfg(feature = "alloc")]
mod math;
mod midpoint;
#[cfg(feature = "serde")]
mod serialization;
#[cfg(feature = "serde")]
pub use serialization::deserialize_exact;
mod rational;
mod reduction;
#[cfg(target_arch = "x86_64")]
mod simd;
mod status;
#[cfg(feature = "alloc")]
mod surd;
mod traits;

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
pub use ball::Ball;
#[doc(inline)]
pub use bid::{Bid32, Bid64, Bid96, Bid128, Bid256};
#[cfg(feature = "alloc")]
use coeff::Coeff::{self, Small};
#[cfg(feature = "alloc")]
pub use coeff::uint::{CoefficientLimbs, DecimalUint};
#[cfg(feature = "alloc")]
pub use decimal::arithmetic::destination::{DecimalBuffer, DecimalDestination};
#[cfg(feature = "alloc")]
pub use decimal::convert::Parts;
#[cfg(feature = "alloc")]
pub use decimal::expression::{EvalInputs, Expression};
#[cfg(feature = "alloc")]
pub use decimal::series::{Factors, Term};
#[cfg(feature = "alloc")]
pub use decimal::simplified::Simplified;
#[cfg(feature = "alloc")]
pub use decimal::{Context, Decimal, InvalidContext, MAX_EXPONENT, MAX_PRECISION};
#[doc(inline)]
pub use dpd::{Dpd, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256};
#[cfg(feature = "alloc")]
pub use errors::ExactDivisionError;
pub use errors::{ConversionError, ParseError};
pub use fixed::{
    AllocationWeight, ArrowDecimal, ByteOrder, Compact64, DotNetDecimal, EvenShares, Fixed32,
    Fixed64, Fixed96, Fixed128, Fixed256, Numeric, NumericPrecision, PackedDecimal, ParquetDecimal,
    ParquetStorage, PostgresNumeric, Scaled96, Scaled128, Scaled256, read_cbor_decimal,
    write_cbor_decimal,
};
pub use fraction::{ContinuedFraction, Convergents, DecimalFraction};
pub use grouping::{Grouped, Grouping};
pub use interchange::{
    Bits96, Bits256, DecimalExpRound, DecimalHyperbolicRound, DecimalTrigRound,
    context::InterchangeContext,
};
pub use interval::{Interval, IntervalEndpoint, IntervalTarget};
pub use midpoint::Rounding;
#[cfg(feature = "alloc")]
pub use num_bigint::{BigInt, BigUint};
pub use ordered::{Finite, Total};
pub use pairs::{Complex, Dual, PairScalar};
pub use polynomial::Polynomial;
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
pub use status::Status;
#[cfg(feature = "alloc")]
pub use surd::QuadraticSurd;
pub use traits::{
    capabilities::{
        DecimalClassify, DecimalEncoding, DecimalFixed, DecimalFloat, DecimalInterchange,
        DecimalRound,
    },
    const_convert::ConstOperand,
    decompose::DecimalDecompose,
    fused::DecimalFused,
    inspect::{DecimalInspect, Digits},
    integer::DecimalDivRem,
    number::{
        DecimalArithmetic, DecimalConvert, DecimalExp, DecimalHyperbolic, DecimalMath,
        DecimalOperand, DecimalRoots, DecimalSpecial, DecimalTrig,
    },
    polynomial::DecimalPolynomial,
    spacing::{DecimalSpacing, Ulps},
};

#[doc(inline)]
pub use crate::interchange::{Accumulate, BorrowedDot, BorrowedSum, ExactDot, ExactSum};

/// Decimal types, literals, rounding policies and the traits for method calls.
///
/// Import the trait that defines a method on a concrete type. For generic
/// functions, put that trait in the bound. This example works for any
/// decimal representation that implements [`DecimalArithmetic`].
///
/// ```
/// use numkit::prelude::{ConversionError, DecimalArithmetic, Fixed64, d64, dec};
///
/// fn twice<T: DecimalArithmetic>(x: &T) -> Result<T, ConversionError> {
///     x.try_add(x)
/// }
///
/// assert_eq!(twice(&dec!(1.25 as Fixed64<2>))?.raw(), 250);
/// assert_eq!(twice(&d64::ONE)?, dec!(2 as d64));
/// # Ok::<(), ConversionError>(())
/// ```
///
/// With `alloc` the prelude also includes `Decimal`, `Context` and `Rational`.
/// Import specialized tools such as [`crate::ExactDot`] from the crate root.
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
        Fixed256, InterchangeContext, Interval, IntervalEndpoint, IntervalTarget, Numeric,
        NumericPrecision, Population, Rational32, Rational64, Rational128, Rational256,
        RationalContext, RationalRounding, Rounding, Scaled96, Scaled128, Scaled256, Status, Ulps,
        d32, d64, d96, d128, d256, dec,
    };
    #[cfg(feature = "alloc")]
    pub use crate::{Context, Decimal, Rational};
}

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

// Keep each doctest failure tied to its guide and source line.
#[cfg(doctest)]
#[doc = include_str!("../../../docs/guides/allocation.md")]
mod allocation_guide {}

#[cfg(doctest)]
#[doc = include_str!("../../../docs/guides/rounding.md")]
mod rounding_guide {}

#[cfg(all(doctest, feature = "alloc"))]
#[doc = include_str!("../../../docs/guides/precision.md")]
mod precision_guide {}

// Run the reference examples with each feature selection.
#[cfg(doctest)]
#[doc = include_str!("../../../SUPPORT.md")]
mod support {}

#[cfg(kani)]
mod proofs;
