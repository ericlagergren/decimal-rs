//! Decimal, rational, interval, complex and dual number arithmetic for Rust.
//!
//! The default build uses only `core`. [`DecimalMath`] works
//! on [`Bid32`], [`Bid64`], [`Bid96`], [`Bid128`], [`Bid256`],
//! [`Dpd32`], [`Dpd64`], [`Dpd96`], [`Dpd128`], [`Dpd256`],
//! [`Fixed32`], [`Fixed64`], [`Fixed96`], [`Fixed128`], [`Fixed256`], [`Numeric`],
//! [`Scaled96`], [`Scaled128`], [`Compact64`], [`Scaled256`] and [`DotNetDecimal`]. Use [`Dpd`] to preserve raw densely packed encodings.
//! Enable `alloc` for arbitrary precision, contexts and adaptive storage in
//! [`ExactSum`] and [`ExactDot`] for decimal96, decimal128 and decimal256.
//! With `alloc`, radian functions on
//! decimal256 and runtime-scaled formats can use heap storage for arguments
//! beyond the built-in reduction table. Enable `std` for the standard library
//! and all `alloc` functionality. Enable `serde` to serialize
//! all numeric types as strings or, in binary formats, as bytes. Enable `num-traits` for numeric identities, signs,
//! bounds, primitive conversions and fused multiply-add where supported.
//! Enable `postgres-types`, `sqlx` or `diesel` to use decimals as NUMERIC
//! parameters and columns. Enable `serde_json` for exact JSON numbers.
//! The `arbitrary` and `proptest` features generate difficult decimal inputs.
//! Enable `rand` for uniform random numbers.
//! The `bytemuck`, `ctutils` and `zeroize` features implement the traits of
//! those packages for the fixed-width types.
//!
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

// Keep the README examples executable without duplicating the crate docs.
#[cfg(all(doctest, feature = "alloc"))]
#[doc = include_str!("../../../README.md")]
mod readme {}

// The support matrix includes a fixed-only example.
#[cfg(doctest)]
#[doc = include_str!("../../../SUPPORT.md")]
mod support {}

#[cfg(kani)]
mod proofs;
