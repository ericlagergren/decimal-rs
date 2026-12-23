//! Base-ten arithmetic for `no_std` and `std`.
//!
//! # Choosing a representation
//!
//! - [`Decimal`] stores an arbitrary-precision coefficient and a
//!   signed exponent. Use [`Context`] to control rounding and inspect
//!   arithmetic conditions.
//! - [`d32`], [`d64`] and [`d128`] are IEEE decimal interchange
//!   values. Their native encoding is [BID][bid]. [`Dpd`] preserves
//!   the raw bits of a densely packed decimal.
//! - [`Fixed64`], [`Fixed96`] and [`Fixed128`] have a signed
//!   coefficient and a compile-time scale. [`DotNetDecimal`] stores
//!   a variable scale and a separate sign bit.
//!
//! For generic code, [`DecimalMath`] returns the input type and
//! [`DecimalOperand`] lets a context combine different representations.
//! Computations on raw [`Dpd`] words decode them to numerical values.
//!
//! # Precision
//!
//! Parsing a [`Decimal`] preserves all the digits. Arithmetic
//! operators use [`Context::DEFAULT`] (16 significant digits).
//! For other precisions or rounding modes, call the methods on
//! a context directly.
//!
//! ```
//! use decimal::{Context, Decimal, Status};
//!
//! let mut ctx = Context::DECIMAL128;
//! let x: Decimal = "1.00".parse()?;
//! let third = ctx.div(&x, &Decimal::from(3));
//!
//! assert_eq!(third.to_string(), "0.3333333333333333333333333333333333");
//! assert!(ctx.status().contains(Status::INEXACT));
//! # Ok::<(), decimal::ParseError>(())
//! ```
//!
//! # Cargo features
//!
//! The default build uses `core` and `alloc`. Operations on small
//! coefficients usually stay on the stack. An intermediate may
//! require allocation even if the final result fits in a word.
//!
//! - `std` enables standard library support in the dependencies.
//! - `serde` serializes [`Decimal`] as a string, preserving signed
//!   zero, the exponent and diagnostic digits.
//!
//! # Rounding guarantees
//!
//! The elementary arithmetic operations round once. Transcendental
//! functions use guard digits. Results near a rounding boundary or
//! a pole can require more precision than the working context has.
//! See the [verification notes](https://github.com/ericlagergren/decimal-rs/blob/main/VERIFICATION.md).

#![cfg_attr(not(any(feature = "std", test)), no_std)]
#![deny(
    clippy::missing_const_for_fn,
    clippy::missing_docs_in_private_items,
    clippy::missing_errors_doc,
    clippy::unreachable
)]
#![cfg_attr(not(any(feature = "std", test)), deny(clippy::std_instead_of_core))]

extern crate alloc;

mod arithmetic;
pub mod bid;
mod coeff;
mod context;
mod convert;
pub mod dpd;
pub mod fixed;
mod logical;
mod math;
mod midpoint;
mod number;
mod operators;
mod series;
mod simplified;
mod status;
mod text;

use core::{cmp::Ordering, ops};

/// Short name for [`Decimal32`].
pub use Decimal32 as d32;
/// Short name for [`Decimal64`].
pub use Decimal64 as d64;
/// Short name for [`Decimal128`].
pub use Decimal128 as d128;
#[doc(inline)]
pub use bid::{Decimal32, Decimal64, Decimal128};
use coeff::Coeff::{self, Small};
pub use context::{Context, InvalidContext};
pub use convert::{ConversionError, Parts};
#[doc(inline)]
pub use dpd::Dpd;
pub use fixed::{DotNetDecimal, Fixed64, Fixed96, Fixed128};
pub use midpoint::Rounding;
pub use num_bigint::{BigInt, BigUint};
pub use number::{DecimalMath, DecimalOperand};
pub use series::{Factors, Term};
pub use simplified::Simplified;
pub use status::Status;
pub use text::ParseError;

/// Commonly used decimal types and context settings.
pub mod prelude {
    pub use crate::{
        Context, Decimal, DecimalMath, DecimalOperand, Rounding, Status, d32, d64, d128,
    };
}

/// Maximum absolute adjusted exponent for configurable contexts.
pub const MAX_EXPONENT: i64 = 999_999_999_999_999_999;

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
        if exponent.unsigned_abs() > (MAX_EXPONENT + MAX_PRECISION as i64) as u64 {
            return Err(ConversionError::Range);
        }
        Ok(Self::raw(negative, coefficient.into(), exponent))
    }

    /// Returns the unsigned coefficient, or NaN payload.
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
    pub fn precision(&self) -> usize {
        self.coeff.digits()
    }

    /// Exponent of the most significant digit.
    pub fn adjusted(&self) -> i64 {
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

// Keep the README examples executable without duplicating the crate docs.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}

#[cfg(kani)]
mod proofs;
