//! Symmetric bounds in center-radius form.
//!
//! Arithmetic passes through closed intervals. Reconstruct the radius from
//! the larger distance to the rounded midpoint so both endpoints stay inside.
//! This conversion may enlarge the represented set.

use core::fmt;

#[cfg(feature = "alloc")]
use crate::{Context, Decimal, Rounding, interval::directed};
use crate::{
    ConversionError, DecimalArithmetic, DecimalMean, Interval, IntervalEndpoint,
    Rounding::{Ceiling, Floor},
    operators::{accumulate, check, negate, one, operators},
};

/// The closed interval from `center - radius` to `center + radius`.
///
/// The center and radius are finite and the radius is nonnegative.
/// Arithmetic first encloses the operands with outward-rounded intervals,
/// then rounds the midpoint and widens the radius to cover both endpoints.
/// This can give a wider range than carrying an [`Interval`] directly.
///
/// ```
/// use numkit::{Ball, Fixed64};
/// type Cents = Fixed64<2>;
/// let price = Ball::new(Cents::from_raw(500), Cents::from_raw(2))?;
/// let count = Ball::new(Cents::from_raw(300), Cents::ZERO)?;
/// let cost = price.try_mul(count)?;
/// assert_eq!(cost.into_parts(), (Cents::from_raw(1500), Cents::from_raw(6)));
/// # Ok::<(), numkit::ConversionError>(())
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[must_use]
pub struct Ball<T> {
    /// Center of the enclosure.
    center: T,
    /// Maximum distance from the center.
    radius: T,
}

// Enclose every result, rounding outward. Overflow and a divisor enclosure
// that contains zero panic.
operators! {
    [T: IntervalEndpoint + DecimalMean] Ball<T>, [];
    + |a, b| check(a.try_add(*b));
    - |a, b| check(a.try_sub(*b));
    * |a, b| check(a.try_mul(*b));
    / |a, b| check(a.try_div(*b));
}
negate!([T: IntervalEndpoint] Ball<T>, []; |a| check(Ball::new(check(a.center.try_neg()), a.radius)));
accumulate!([T: IntervalEndpoint + DecimalMean] Ball<T>, []; check(Self::new(T::ORIGIN, T::ORIGIN)), check(Self::new(one(), T::ORIGIN)));

// Sums and products are exact. Quotients use the default precision.
#[cfg(feature = "alloc")]
operators! {
    [] Ball<Decimal>, [];
    + |a, b| check(a.add_with(b, &mut { Context::UNLIMITED }));
    - |a, b| check(a.sub_with(b, &mut { Context::UNLIMITED }));
    * |a, b| check(a.mul_with(b, &mut { Context::UNLIMITED }));
    / |a, b| check(a.div_with(b, &mut { Context::DEFAULT }));
}
#[cfg(feature = "alloc")]
negate!([] Ball<Decimal>, []; |a| check(Ball::new(-&a.center, a.radius.clone())));
#[cfg(feature = "alloc")]
accumulate!([] Ball<Decimal>, []; check(Self::new(Decimal::ZERO, Decimal::ZERO)), check(Self::new(Decimal::ONE, Decimal::ZERO)));

impl<T: DecimalArithmetic> Ball<T> {
    /// Create a symmetric enclosure. Even if both inputs fit, its endpoints
    /// may exceed the finite range when converted to an interval.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values and strictly negative radii.
    pub fn new(center: T, radius: T) -> Result<Self, ConversionError> {
        if !center.is_finite() || !radius.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if radius.is_sign_negative() && !radius.is_zero() {
            return Err(ConversionError::Invalid);
        }
        Ok(Self { center, radius })
    }

    /// Center of the enclosure.
    pub const fn center(&self) -> &T {
        &self.center
    }

    /// Maximum absolute distance from the center.
    pub const fn radius(&self) -> &T {
        &self.radius
    }

    /// Take the center and radius without cloning.
    pub fn into_parts(self) -> (T, T) {
        (self.center, self.radius)
    }

    /// Whether the enclosure represents exactly one value.
    pub fn is_singleton(&self) -> bool {
        self.radius.is_zero()
    }

    /// Cover both distances, including any error in the rounded center.
    fn cover(center: T, left: T, right: T) -> Result<Self, ConversionError> {
        Self::new(center, if left > right { left } else { right })
    }
}

impl<T: IntervalEndpoint> Ball<T> {
    /// Enclose the ball in a closed interval.
    ///
    /// # Errors
    ///
    /// Both endpoints must fit the format.
    pub fn try_interval(self) -> Result<Interval<T>, ConversionError> {
        Interval::new(
            self.center.sum_bound(self.radius, true, Floor)?,
            self.center.sum_bound(self.radius, false, Ceiling)?,
        )
    }
}

impl<T: IntervalEndpoint + DecimalMean> Ball<T> {
    /// Round the midpoint to nearest even and round the radius upward.
    ///
    /// # Errors
    ///
    /// The midpoint and radius must fit the format.
    pub fn try_from_interval(interval: Interval<T>) -> Result<Self, ConversionError> {
        let (lo, hi) = interval.bounds();
        let center = T::try_mean(&[lo, hi])?;
        Self::cover(
            center,
            center.sum_bound(lo, true, Ceiling)?,
            hi.sum_bound(center, true, Ceiling)?,
        )
    }

    /// Enclose sums of two independent values.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable intermediate or final values.
    pub fn try_add(self, b: Self) -> Result<Self, ConversionError> {
        Self::try_from_interval(self.try_interval()?.try_add(b.try_interval()?)?)
    }

    /// Enclose differences of two independent values.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable intermediate or final values.
    pub fn try_sub(self, b: Self) -> Result<Self, ConversionError> {
        Self::try_from_interval(self.try_interval()?.try_sub(b.try_interval()?)?)
    }

    /// Enclose products of two independent values.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable intermediate or final values.
    pub fn try_mul(self, b: Self) -> Result<Self, ConversionError> {
        Self::try_from_interval(self.try_interval()?.try_mul(b.try_interval()?)?)
    }

    /// Enclose quotients over a strictly positive or negative divisor.
    ///
    /// # Errors
    ///
    /// Rejects a divisor enclosure containing zero or unrepresentable values.
    pub fn try_div(self, b: Self) -> Result<Self, ConversionError> {
        Self::try_from_interval(self.try_interval()?.try_div(b.try_interval()?)?)
    }

    /// Enclose nonnegative square roots.
    ///
    /// # Errors
    ///
    /// Rejects a negative lower endpoint or unrepresentable values.
    pub fn try_sqrt(self) -> Result<Self, ConversionError> {
        Self::try_from_interval(self.try_interval()?.try_sqrt()?)
    }
}

/// Arbitrary-precision balls accumulate arithmetic flags in the supplied
/// context. The midpoint rounds to nearest even and bounds round outward.
#[cfg(feature = "alloc")]
impl Ball<Decimal> {
    /// Enclose the ball at the given precision and exponent limits.
    ///
    /// # Errors
    ///
    /// Both endpoints must fit the context.
    pub fn interval_with(&self, cx: &mut Context) -> Result<Interval<Decimal>, ConversionError> {
        Interval::new(
            directed(cx, Floor, |c| c.sub(&self.center, &self.radius))?,
            directed(cx, Ceiling, |c| c.add(&self.center, &self.radius))?,
        )
    }

    /// Enclose both endpoints, including any midpoint rounding error.
    ///
    /// # Errors
    ///
    /// Rejects a midpoint or radius outside arithmetic limits.
    pub fn from_interval_with(
        interval: Interval<Decimal>,
        cx: &mut Context,
    ) -> Result<Self, ConversionError> {
        let (lo, hi) = interval.into_bounds();
        let endpoints = [lo, hi];
        let mut work = cx.with_rounding(Rounding::HalfEven);
        work.clear_status();
        let center = match work.mean(&endpoints) {
            // Exact division uses the library-wide limits. Apply the caller's
            // exponent range even when both distances will be zero.
            Ok(x) if work.exact => Ok(work.finish(x, false)),
            result => result,
        };
        cx.raise(work.status());
        let center = center?;
        if !center.is_finite() {
            return Err(ConversionError::Range);
        }
        let [lo, hi] = &endpoints;
        let left = directed(cx, Ceiling, |c| c.sub(&center, lo))?;
        let right = directed(cx, Ceiling, |c| c.sub(hi, &center))?;
        Self::cover(center, left, right)
    }

    /// Enclose sums at the given precision and exponent limits.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable intermediate or final values.
    pub fn add_with(&self, b: &Self, cx: &mut Context) -> Result<Self, ConversionError> {
        Self::from_interval_with(
            self.interval_with(cx)?
                .add_with(&b.interval_with(cx)?, cx)?,
            cx,
        )
    }

    /// Enclose differences at the given precision and exponent limits.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable intermediate or final values.
    pub fn sub_with(&self, b: &Self, cx: &mut Context) -> Result<Self, ConversionError> {
        Self::from_interval_with(
            self.interval_with(cx)?
                .sub_with(&b.interval_with(cx)?, cx)?,
            cx,
        )
    }

    /// Enclose products at the given precision and exponent limits.
    ///
    /// # Errors
    ///
    /// Rejects unrepresentable intermediate or final values.
    pub fn mul_with(&self, b: &Self, cx: &mut Context) -> Result<Self, ConversionError> {
        Self::from_interval_with(
            self.interval_with(cx)?
                .mul_with(&b.interval_with(cx)?, cx)?,
            cx,
        )
    }

    /// Enclose quotients over a strictly positive or negative divisor.
    ///
    /// # Errors
    ///
    /// Rejects a divisor enclosure containing zero or unrepresentable values.
    pub fn div_with(&self, b: &Self, cx: &mut Context) -> Result<Self, ConversionError> {
        Self::from_interval_with(
            self.interval_with(cx)?
                .div_with(&b.interval_with(cx)?, cx)?,
            cx,
        )
    }

    /// Enclose nonnegative square roots.
    ///
    /// # Errors
    ///
    /// Rejects a negative lower endpoint or unrepresentable values.
    pub fn sqrt_with(&self, cx: &mut Context) -> Result<Self, ConversionError> {
        Self::from_interval_with(self.interval_with(cx)?.sqrt_with(cx)?, cx)
    }
}

impl<T: fmt::Display> fmt::Display for Ball<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ± {}", self.center, self.radius)
    }
}
