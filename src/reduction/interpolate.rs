//! Linear interpolation and lookup on nonuniform calibration grids.
use super::Rounded;
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalClassify,
    DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128,
    Fixed256, InterchangeContext, Numeric, Rounding, Scaled96, Scaled128, Scaled256, Status,
};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal};

/// Interpolate or extrapolate a straight line given two (x,y) points.
/// The input coordinates must be distinct. Either order is accepted.
/// No slope, difference or product is rounded before the final division.
pub trait DecimalInterpolate: Sized {
    /// Evaluate the line at this coordinate, rounding ties to even.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite data, duplicate coordinates and range errors.
    fn try_interpolate(&self, a: &(Self, Self), b: &(Self, Self)) -> Result<Self, ConversionError> {
        Ok(self.try_interpolate_round(a, b, Rounding::HalfEven)?.0)
    }
    /// Evaluate the line with explicit rounding and return final conditions.
    ///
    /// # Errors
    ///
    /// As for [`Self::try_interpolate`].
    fn try_interpolate_round(
        &self,
        a: &(Self, Self),
        b: &(Self, Self),
        mode: Rounding,
    ) -> Rounded<Self>;
    /// Require an exactly representable result.
    ///
    /// # Errors
    ///
    /// Also rejects inexact answers.
    fn try_interpolate_exact(
        &self,
        a: &(Self, Self),
        b: &(Self, Self),
    ) -> Result<Self, ConversionError>;
}

/// A validated, borrowed table with logarithmic-time lookup. No allocation
/// or sorting is needed. An exact knot retains its original representation.
///
/// ```
/// use decimal::{Fixed64, LinearTable};
/// let f = Fixed64::<1>::from_raw;
/// let points = [(f(0), f(0)), (f(20), f(60)), (f(50), f(90))];
/// let table = LinearTable::new(&points)?;
/// assert_eq!(table.at(&f(30))?, f(70));
/// # Ok::<(), decimal::ConversionError>(())
/// ```
#[derive(Clone, Copy, Debug)]
pub struct LinearTable<'a, T>(&'a [(T, T)]);

impl<'a, T: DecimalClassify + DecimalInterpolate + Clone> LinearTable<'a, T> {
    /// Validate the coordinates and ordinates once.
    ///
    /// # Errors
    ///
    /// Requires at least two finite points with strictly increasing abscissas.
    pub fn new(points: &'a [(T, T)]) -> Result<Self, ConversionError> {
        if points.iter().any(|(x, y)| !x.is_finite() || !y.is_finite()) {
            return Err(ConversionError::NonFinite);
        }
        if points.len() < 2
            || points
                .windows(2)
                .any(|pair| matches!(pair, [a,b] if a.0>=b.0))
        {
            return Err(ConversionError::Invalid);
        }
        Ok(Self(points))
    }

    /// Evaluate inside the closed domain with ties to even.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs, out-of-range coordinates and arithmetic errors.
    pub fn at(&self, x: &T) -> Result<T, ConversionError> {
        if !x.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        let i = self.0.partition_point(|p| p.0 < *x);
        let (lower, upper) = self.0.split_at(i);
        let b = upper.first().ok_or(ConversionError::Range)?;
        if b.0 == *x {
            return Ok(b.1.clone());
        }
        let a = lower.last().ok_or(ConversionError::Range)?;
        x.try_interpolate(a, b)
    }
}

/// Expand y0*(x1-x)+y1*(x-x0) and x1-x0 into four signed weights.
/// Even x1-x0 need not fit the destination type.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Evaluate the line through a and b at this coordinate.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, equal abscissas and fixed overflow.
            pub const fn interpolate_round(
                &self, a: &(Self, Self), b: &(Self, Self), mode: Rounding,
            ) -> Rounded<Self> {
                Self::signed_mean::<true>(&[a.1, a.1, b.1, b.1], &[b.0, *self, *self, a.0], mode)
            }

            /// Evaluate the line with ties to even. Extrapolation is allowed.
            ///
            /// # Errors
            ///
            /// As for [`Self::interpolate_round`].
            pub const fn interpolate(&self, a: &(Self, Self), b: &(Self, Self)) -> Result<Self, ConversionError> {
                match self.interpolate_round(a, b, Rounding::HalfEven) {
                    Ok((v, _)) => Ok(v),
                    Err(e) => Err(e),
                }
            }

            /// Require an exactly representable value on this line.
            ///
            /// # Errors
            ///
            /// Also rejects inexact results.
            pub const fn interpolate_exact(&self, a: &(Self, Self), b: &(Self, Self)) -> Result<Self, ConversionError> {
                exact!(self.interpolate_round(a, b, Rounding::HalfEven))
            }
        }
        impl$(<$(const $s:i16),+>)? DecimalInterpolate for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_interpolate_round(&self, a: &(Self,Self), b: &(Self,Self), mode: Rounding) -> Rounded<Self> {
                self.interpolate_round(a, b, mode)
            }
            fn try_interpolate_exact(&self, a: &(Self,Self), b: &(Self,Self)) -> Result<Self, ConversionError> {
                self.interpolate_exact(a, b)
            }
        }
    };
}
crate::traits::decompose::formats!(bounded);

impl InterchangeContext {
    /// Evaluate a line and record the final quotient flags.
    ///
    /// # Errors
    ///
    /// As for [`DecimalInterpolate::try_interpolate`].
    pub fn interpolate<T: crate::DecimalInterchange + DecimalInterpolate>(
        &mut self,
        x: T,
        a: &(T, T),
        b: &(T, T),
    ) -> Result<T, ConversionError> {
        Ok(self.record(x.try_interpolate_round(a, b, self.rounding)?))
    }
}

#[cfg(feature = "alloc")]
impl Context {
    /// Interpolate with exact weights and one division in this context.
    ///
    /// # Errors
    ///
    /// As for [`DecimalInterpolate::try_interpolate`]. An exact context
    /// also rejects nonterminating answers.
    pub fn interpolate(
        &mut self,
        x: &Decimal,
        a: &(Decimal, Decimal),
        b: &(Decimal, Decimal),
    ) -> Result<Decimal, ConversionError> {
        self.weighted_mean(
            &[a.1.clone(), a.1.clone(), b.1.clone(), b.1.clone()],
            &[b.0.clone(), -x, x.clone(), -&a.0],
        )
    }
}

#[cfg(feature = "alloc")]
impl DecimalInterpolate for Decimal {
    fn try_interpolate_round(
        &self,
        a: &(Self, Self),
        b: &(Self, Self),
        mode: Rounding,
    ) -> Rounded<Self> {
        let mut cx = Context::DEFAULT.with_rounding(mode);
        Ok((cx.interpolate(self, a, b)?, cx.status()))
    }
    fn try_interpolate_exact(
        &self,
        a: &(Self, Self),
        b: &(Self, Self),
    ) -> Result<Self, ConversionError> {
        let mut cx = Context::UNLIMITED;
        cx.interpolate(self, a, b)
    }
}
