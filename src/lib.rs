//! Arbitrary precision decimal floating point, IEEE interchange values and fixed point.
//!
//! ```
//! use decimal::{Context, Decimal, Status};
//! let mut ctx = Context::DECIMAL128;
//! let x: Decimal = "1.00".parse()?;
//! let third = ctx.div(&x, &Decimal::from(3));
//! assert_eq!(third.to_string(), "0.3333333333333333333333333333333333");
//! assert!(ctx.status().contains(Status::INEXACT));
//! # Ok::<(), decimal::ParseError>(())
//! ```
#![cfg_attr(not(any(feature = "std", test)), no_std)]
#![forbid(unsafe_code)]
#![deny(missing_docs, rust_2018_idioms)]

extern crate alloc;
mod arithmetic;
mod coeff;
mod context;
mod convert;
mod fixed;
mod ieee;
mod logical;
mod math;
mod midpoint;
mod series;
mod simplified;
pub use simplified::Simplified;
mod text;

pub use context::{Context, InvalidContext, Rounding, Status};
pub use convert::{ConversionError, Parts};
pub use fixed::{DotNetDecimal, Fixed128, Fixed64, Fixed96};
pub use ieee::{Decimal128, Decimal32, Decimal64, Dpd};
pub use num_bigint::{BigInt, BigUint};
pub use series::{Factors, Term};
pub use text::ParseError;

use coeff::Coeff::{self, Small};
use core::{cmp::Ordering, ops};

/// Maximum absolute adjusted exponent for configurable contexts.
pub const MAX_EXPONENT: i64 = 999_999_999_999_999_999;
/// Precision limit for [`Context::new`] and [`Context::UNLIMITED`], in decimal digits.
pub const MAX_PRECISION: usize = 10_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Finite,
    Infinite,
    Quiet,
    Signaling,
}

/// A signed coefficient times a power of ten, infinity, or NaN.
///
/// Parsing is exact. Operators use the default context (16 significant digits).
/// Use explicit [`Context`] methods to choose precision and inspect flags.
#[derive(Clone, Debug)]
#[must_use]
pub struct Decimal {
    coeff: Coeff,
    exp: i64,
    neg: bool,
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
    const fn raw(neg: bool, coeff: Coeff, exp: i64) -> Self {
        Self {
            neg,
            coeff,
            exp,
            kind: Kind::Finite,
        }
    }
    /// Constructs `value × 10^(-scale)`.
    pub const fn new(value: i128, scale: i32) -> Self {
        Self::raw(value < 0, Small(value.unsigned_abs()), -(scale as i64))
    }
    /// Constructs a finite value, preserving negative zero.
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
    pub fn mantissa(&self) -> Option<u128> {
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
    pub fn is_zero(&self) -> bool {
        self.is_finite() && self.coeff == Small(0)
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
    pub fn with_sign(mut self, negative: bool) -> Self {
        self.neg = negative;
        self
    }
    /// Checks exponent equality. All NaNs share a quantum, as do both infinities.
    pub fn same_quantum(&self, b: &Self) -> bool {
        (self.is_nan() && b.is_nan()) || (self.kind == b.kind && self.exp == b.exp)
    }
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
        if self.neg {
            ord.reverse()
        } else {
            ord
        }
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
macro_rules! op {
    ($trait:ident,$name:ident,$assign:ident,$method:ident) => {
        impl ops::$trait for &Decimal {
            type Output = Decimal;
            fn $name(self, rhs: Self) -> Decimal {
                Context::default().$name(self, rhs)
            }
        }
        impl ops::$trait for Decimal {
            type Output = Self;
            fn $name(self, rhs: Self) -> Self {
                (&self).$name(&rhs)
            }
        }
        impl ops::$trait<&Decimal> for Decimal {
            type Output = Self;
            fn $name(self, rhs: &Self) -> Self {
                (&self).$name(rhs)
            }
        }
        impl ops::$trait<Decimal> for &Decimal {
            type Output = Decimal;
            fn $name(self, rhs: Decimal) -> Decimal {
                self.$name(&rhs)
            }
        }
        impl ops::$assign<&Decimal> for Decimal {
            fn $method(&mut self, rhs: &Self) {
                *self = ops::$trait::$name(&*self, rhs)
            }
        }
        impl ops::$assign for Decimal {
            fn $method(&mut self, rhs: Self) {
                self.$method(&rhs)
            }
        }
    };
}
op!(Add, add, AddAssign, add_assign);
op!(Sub, sub, SubAssign, sub_assign);
op!(Mul, mul, MulAssign, mul_assign);
op!(Div, div, DivAssign, div_assign);
op!(Rem, rem, RemAssign, rem_assign);

// Keep the README examples executable without duplicating the crate docs.
#[cfg(doctest)]
#[doc = include_str!("../README.md")]
mod readme {}

#[cfg(kani)]
mod proofs;
