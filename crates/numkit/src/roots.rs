//! Polynomial bisection with a sign-change invariant.
//!
//! Bounded evaluation encloses the polynomial at each trial point. If the
//! sign remains ambiguous, retain the last valid bracket. Only a proven
//! zero permits an exact stop. A bracket alone says nothing about uniqueness.

use core::cmp::Ordering;

#[cfg(feature = "alloc")]
use crate::{Context, Decimal, Status};
use crate::{ConversionError, DecimalArithmetic, DecimalMean, Interval, IntervalEndpoint};

/// Reason a polynomial root search stopped.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum RootStop {
    /// An exact zero was established.
    Exact,
    /// No strictly interior midpoint was obtained in the current format.
    Resolution,
    /// The outward-rounded polynomial enclosure straddled or touched zero.
    UncertainSign,
    /// The requested number of midpoint evaluations was reached.
    Limit,
}

/// A closed bracket containing at least one real root. A nonsingleton
/// result has opposite polynomial signs at its endpoints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[must_use]
pub struct RootBracket<T> {
    /// Left endpoint.
    pub lower: T,
    /// Right endpoint.
    pub upper: T,
    /// Number of midpoint evaluations, excluding endpoint checks.
    pub iterations: u32,
    /// Why the search stopped.
    pub stop: RootStop,
}

/// Find a real root of a polynomial with coefficients in descending order.
/// Supply a sign change or an exact endpoint root. Bisection need not
/// detect interior roots of even multiplicity. No uniqueness is implied.
/// Bounded formats use interval Horner evaluation, and arbitrary precision
/// uses exact arithmetic subject to expansion limits.
///
/// ```
/// use numkit::{DecimalPolynomialRoot, RootStop, d64};
/// let c = [d64::ONE, d64::ZERO, "-2".parse()?];
/// let r = d64::try_polyroot(&c, d64::ONE, "2".parse()?, 64)?;
/// assert_ne!(r.stop, RootStop::Limit);
/// assert!(r.lower < r.upper);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub trait DecimalPolynomialRoot: Sized {
    /// Bisect until an exact root, a numerical limit or the iteration budget.
    ///
    /// # Errors
    ///
    /// Rejects empty inputs, nonfinite values, reversed or unbracketed
    /// endpoints, unresolved endpoint signs and arithmetic range errors.
    fn try_polyroot(
        c: &[Self],
        lower: Self,
        upper: Self,
        limit: u32,
    ) -> Result<RootBracket<Self>, ConversionError>;
}

/// Construct a singleton only after establishing exact equality to zero.
fn exact<T: Clone>(x: T, iterations: u32) -> RootBracket<T> {
    RootBracket {
        lower: x.clone(),
        upper: x,
        iterations,
        stop: RootStop::Exact,
    }
}

/// An uncertain sign must never discard either half of the bracket.
fn bisect<T: DecimalArithmetic>(
    c: &[T],
    mut lower: T,
    mut upper: T,
    limit: u32,
    sign: impl Fn(&T) -> Result<Option<Ordering>, ConversionError>,
    mean: impl Fn(&[T]) -> Result<T, ConversionError>,
) -> Result<RootBracket<T>, ConversionError> {
    if c.is_empty() || lower > upper {
        return Err(ConversionError::Invalid);
    }
    if !lower.is_finite() || !upper.is_finite() || c.iter().any(|a| !a.is_finite()) {
        return Err(ConversionError::NonFinite);
    }
    let left = sign(&lower)?;
    if left == Some(Ordering::Equal) {
        return Ok(exact(lower, 0));
    }
    let right = sign(&upper)?;
    if right == Some(Ordering::Equal) {
        return Ok(exact(upper, 0));
    }
    if left.is_none() || right.is_none() {
        return Err(ConversionError::Inexact);
    }
    if left == right {
        return Err(ConversionError::Invalid);
    }
    let mut iterations = 0;
    let stop = loop {
        if iterations == limit {
            break RootStop::Limit;
        }
        let mid = mean(&[lower.clone(), upper.clone()])?;
        if mid <= lower || mid >= upper {
            break RootStop::Resolution;
        }
        iterations += 1;
        match sign(&mid)? {
            Some(Ordering::Equal) => return Ok(exact(mid, iterations)),
            None => break RootStop::UncertainSign,
            side if side == left => lower = mid,
            _ => upper = mid,
        }
    };
    Ok(RootBracket {
        lower,
        upper,
        iterations,
        stop,
    })
}

impl<T: IntervalEndpoint + DecimalMean> DecimalPolynomialRoot for T {
    fn try_polyroot(
        c: &[T],
        lower: T,
        upper: T,
        limit: u32,
    ) -> Result<RootBracket<T>, ConversionError> {
        bisect(
            c,
            lower,
            upper,
            limit,
            |x| {
                let x = Interval::singleton(*x)?;
                let Some((lead, tail)) = c.split_first() else {
                    return Err(ConversionError::Invalid);
                };
                let mut y = Interval::singleton(*lead)?;
                for a in tail {
                    y = y.try_mul_add(x, Interval::singleton(*a)?)?;
                }
                Ok(if y.contains_zero() {
                    y.is_singleton().then_some(Ordering::Equal)
                } else if y.lower().is_sign_negative() {
                    Some(Ordering::Less)
                } else {
                    Some(Ordering::Greater)
                })
            },
            T::try_mean,
        )
    }
}

#[cfg(feature = "alloc")]
impl DecimalPolynomialRoot for Decimal {
    fn try_polyroot(
        c: &[Self],
        lower: Self,
        upper: Self,
        limit: u32,
    ) -> Result<RootBracket<Self>, ConversionError> {
        bisect(
            c,
            lower,
            upper,
            limit,
            |x| {
                let mut cx = Context::UNLIMITED;
                let v = cx.polyval(x, c);
                if !v.is_finite()
                    || cx.status().intersects(
                        Status::INEXACT | Status::OVERFLOW | Status::INSUFFICIENT_STORAGE,
                    )
                {
                    return Err(ConversionError::Range);
                }
                Ok(v.partial_cmp(&Self::ZERO))
            },
            Self::mean_exact,
        )
    }
}
