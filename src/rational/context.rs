//! Explicitly bounded operations. Intermediate ratios may exceed the
//! destination width. Apply the budget before the final range check.

use super::{Parts, RationalRounding, Wide, greater, mask};
use crate::{ConversionError, Status};

/// Independent nonzero magnitude budgets. The sign is free. Each operation
/// returns its own status. An impossible directed bound returns Range.
///
/// ```
/// use decimal::{Rational32, RationalContext, RationalRounding, Status};
/// let cx = RationalContext::new(5, 3, RationalRounding::Nearest)?;
/// let pi = Rational32::new(355,113)?;
/// let (x,flags) = pi.mul_round(Rational32::ONE, cx)?;
/// assert_eq!(x, Rational32::new(22,7)?);
/// assert!(flags.contains(Status::INEXACT));
/// # Ok::<(), decimal::ConversionError>(())
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct RationalContext {
    /// Maximum bits in the absolute numerator.
    n: u32,
    /// Maximum bits in the positive denominator.
    d: u32,
    /// Selection rule.
    mode: RationalRounding,
}

impl RationalContext {
    /// Construct an explicit approximation policy.
    ///
    /// # Errors
    ///
    /// Both bit counts must be positive.
    pub const fn new(n: u32, d: u32, mode: RationalRounding) -> Result<Self, ConversionError> {
        if n == 0 || d == 0 {
            return Err(ConversionError::Invalid);
        }
        Ok(Self { n, d, mode })
    }

    /// Both flags mean the exact value was replaced.
    const CHANGED: Status = Status(Status::INEXACT.0 | Status::ROUNDED.0);

    /// Intersect the budgets with the signed storage endpoints.
    pub(super) const fn finish(
        self,
        x: Parts,
        bits: u32,
    ) -> Result<(Parts, Status), ConversionError> {
        let n = if self.n < bits {
            mask(self.n)
        } else if x.neg {
            Wide::ONE.wrapping_shl((bits - 1) as usize)
        } else {
            mask(bits - 1)
        };
        let d = mask(if self.d < bits { self.d } else { bits });
        if !greater(x.n, n) && !greater(x.d, d) {
            return Ok((x, Status::EMPTY));
        }
        match x.bounded(n, d, self.mode) {
            Ok(y) => Ok((y, Self::CHANGED)),
            Err(e) => Err(e),
        }
    }
}

#[cfg(feature = "alloc")]
use super::Rational;

#[cfg(feature = "alloc")]
impl RationalContext {
    /// Apply the budget after exact evaluation.
    ///
    /// # Errors
    ///
    /// A directed result may lie outside the allowed range.
    pub fn round(self, x: &Rational) -> Result<(Rational, Status), ConversionError> {
        let y = x.limit_bits(self.n, self.d, self.mode)?;
        let flags = if x == &y {
            Status::EMPTY
        } else {
            Self::CHANGED
        };
        Ok((y, flags))
    }
    /// Add exactly, then approximate.
    ///
    /// # Errors
    ///
    /// Rejects an impossible direction.
    pub fn add(self, x: &Rational, y: &Rational) -> Result<(Rational, Status), ConversionError> {
        self.round(&(x + y))
    }
    /// Subtract exactly, then approximate.
    ///
    /// # Errors
    ///
    /// Rejects an impossible direction.
    pub fn sub(self, x: &Rational, y: &Rational) -> Result<(Rational, Status), ConversionError> {
        self.round(&(x - y))
    }
    /// Multiply exactly, then approximate.
    ///
    /// # Errors
    ///
    /// Rejects an impossible direction.
    pub fn mul(self, x: &Rational, y: &Rational) -> Result<(Rational, Status), ConversionError> {
        self.round(&(x * y))
    }
    /// Divide exactly, then approximate.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor or an impossible direction.
    pub fn div(self, x: &Rational, y: &Rational) -> Result<(Rational, Status), ConversionError> {
        self.round(&x.checked_div(y)?)
    }
}
