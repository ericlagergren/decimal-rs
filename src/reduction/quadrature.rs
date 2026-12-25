//! Uniform-grid quadrature with a single rounding of the weighted sum.
use super::{Bins, Rounded};
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, InterchangeContext,
    Numeric, Rounding, Scaled96, Scaled128, Scaled256, Status,
    bounded::{Value, product_256},
};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal};

/// Numerical integration of equally spaced function samples. The step
/// is the signed distance between consecutive nodes, not the full span.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quadrature {
    /// Piecewise linear interpolant. Requires at least two points.
    Trapezoid,
    /// Composite Simpson's 1/3 rule. Requires an odd count of at least three points.
    Simpson,
}

impl Quadrature {
    /// Common divisor of the integer weights, or zero for an invalid grid.
    const fn divisor(self, len: usize) -> u64 {
        match self {
            Self::Trapezoid if len >= 2 => 2,
            Self::Simpson if len >= 3 && len % 2 == 1 => 3,
            _ => 0,
        }
    }

    /// Each interior Simpson node belongs to one or two adjacent panels.
    const fn weight(self, index: usize, last: usize) -> u8 {
        if index == 0 || index == last {
            1
        } else if matches!(self, Self::Simpson) && index % 2 == 1 {
            4
        } else {
            2
        }
    }
}

/// Composite quadrature. Only the final quotient is rounded. The rounding
/// flags describe arithmetic on the supplied data, not quadrature error.
///
/// ```
/// use decimal::{DecimalQuadrature, Fixed64, Quadrature};
/// type T = Fixed64<2>;
/// // Integral of x³ from 0 to 2 at step 1.
/// let y = [0,100,800].map(T::from_raw);
/// assert_eq!(T::try_integrate(&y,T::from_raw(100),Quadrature::Simpson)?.raw(),400);
/// # Ok::<(), decimal::ConversionError>(())
/// ```
pub trait DecimalQuadrature: Sized {
    /// Integrate using half-even rounding.
    ///
    /// # Errors
    ///
    /// Rejects invalid sample counts, nonfinite inputs and range errors.
    fn try_integrate(y: &[Self], step: Self, rule: Quadrature) -> Result<Self, ConversionError> {
        Ok(Self::try_integrate_round(y, step, rule, Rounding::HalfEven)?.0)
    }

    /// Integrate with a specified rounding direction and return final flags.
    ///
    /// # Errors
    ///
    /// Rejects invalid sample counts, nonfinite inputs and range errors.
    fn try_integrate_round(
        y: &[Self],
        step: Self,
        rule: Quadrature,
        mode: Rounding,
    ) -> Rounded<Self>;

    /// Require the quadrature result to be exactly representable.
    ///
    /// # Errors
    ///
    /// Also rejects inexact results, including nonterminating quotients.
    fn try_integrate_exact(
        y: &[Self],
        step: Self,
        rule: Quadrature,
    ) -> Result<Self, ConversionError>;
}

/// Expand only the slice traversal and native conversion for each type.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Single-rounding uniform quadrature with sticky conditions.
            ///
            /// # Errors
            ///
            /// Rejects malformed grids, nonfinite values and fixed-point overflow.
            pub const fn integrate_round(
                y: &[Self], step: Self, rule: Quadrature, mode: Rounding,
            ) -> Rounded<Self> {
                let divisor = rule.divisor(y.len());
                if divisor == 0 { return Err(ConversionError::Invalid); }
                let Some(h) = step.finite_value() else { return Err(ConversionError::NonFinite) };
                let mut low = i64::MAX;
                let mut signs = 0;
                let mut rest = y;
                while let [x, tail @ ..] = rest {
                    let Some(v) = x.finite_value() else { return Err(ConversionError::NonFinite) };
                    if v.e < low { low = v.e; }
                    signs |= if v.neg ^ h.neg { 2 } else { 1 };
                    rest = tail;
                }
                let mut bins = Bins::new(low + h.e);
                loop {
                    let mut rest = y;
                    while let [x, tail @ ..] = rest {
                        let Some(v) = x.finite_value() else { return Err(ConversionError::NonFinite) };
                        let term = Value::new(v.neg ^ h.neg, product_256(v.m,h.m), v.e + h.e);
                        let mut k = rule.weight(y.len() - rest.len(), y.len() - 1);
                        // Four additions avoid widening the full 512-bit product.
                        while k > 0 {
                            bins.add(term);
                            k -= 1;
                        }
                        rest = tail;
                    }
                    if !bins.advance() { break; }
                }
                let (head, neg) = bins.finish(signs, mode);
                Self::finish_reduction(head.divide(divisor).value(neg, low + h.e), mode)
            }

            /// Integrate equally spaced samples with ties to even.
            ///
            /// # Errors
            ///
            /// See [`Self::integrate_round`].
            pub const fn integrate(y: &[Self], step: Self, rule: Quadrature) -> Result<Self, ConversionError> {
                match Self::integrate_round(y, step, rule, Rounding::HalfEven) {
                    Ok((v, _)) => Ok(v),
                    Err(e) => Err(e),
                }
            }

            /// Require exact arithmetic on the supplied samples.
            ///
            /// # Errors
            ///
            /// Also rejects an inexact final result.
            pub const fn integrate_exact(y: &[Self], step: Self, rule: Quadrature) -> Result<Self, ConversionError> {
                exact!(Self::integrate_round(y, step, rule, Rounding::HalfEven))
            }
        }
        impl$(<$(const $s:i16),+>)? DecimalQuadrature for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_integrate_round(y: &[Self], step: Self, rule: Quadrature, mode: Rounding) -> Rounded<Self> {
                Self::integrate_round(y, step, rule, mode)
            }
            fn try_integrate_exact(y: &[Self], step: Self, rule: Quadrature) -> Result<Self, ConversionError> {
                Self::integrate_exact(y, step, rule)
            }
        }
    };
}
crate::traits::decompose::formats!(bounded);

impl InterchangeContext {
    /// Integrate and merge conditions from the final quotient.
    ///
    /// # Errors
    ///
    /// As for [`DecimalQuadrature::try_integrate`].
    pub fn integrate<T: crate::DecimalInterchange + DecimalQuadrature>(
        &mut self,
        y: &[T],
        step: T,
        rule: Quadrature,
    ) -> Result<T, ConversionError> {
        Ok(self.record(T::try_integrate_round(y, step, rule, self.rounding)?))
    }
}

#[cfg(feature = "alloc")]
impl Context {
    /// Integrate samples with exact products and a single division.
    ///
    /// # Errors
    ///
    /// Rejects invalid grids, nonfinite operands, excessive expansion
    /// and inexact results in an exact context.
    pub fn integrate(
        &mut self,
        y: &[Decimal],
        step: &Decimal,
        rule: Quadrature,
    ) -> Result<Decimal, ConversionError> {
        use super::big::{Total, ratio};
        let divisor = rule.divisor(y.len());
        if divisor == 0 {
            return Err(ConversionError::Invalid);
        }
        if !step.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        let mut sum = Total::new();
        for (i, x) in y.iter().enumerate() {
            if !x.is_finite() {
                return Err(ConversionError::NonFinite);
            }
            let term = Decimal::raw(x.neg ^ step.neg, x.coeff.mul(&step.coeff), x.exp + step.exp);
            for _ in 0..rule.weight(i, y.len() - 1) {
                sum.push(&term)?;
            }
        }
        let divisor = Decimal::from(divisor);
        let sum = self.dividend(sum, &divisor);
        ratio(self, sum, divisor)
    }
}

#[cfg(feature = "alloc")]
impl DecimalQuadrature for Decimal {
    fn try_integrate_round(
        y: &[Self],
        step: Self,
        rule: Quadrature,
        mode: Rounding,
    ) -> Rounded<Self> {
        let mut cx = Context::DEFAULT.with_rounding(mode);
        Ok((cx.integrate(y, &step, rule)?, cx.status()))
    }
    fn try_integrate_exact(
        y: &[Self],
        step: Self,
        rule: Quadrature,
    ) -> Result<Self, ConversionError> {
        let mut cx = Context::UNLIMITED;
        cx.integrate(y, &step, rule)
    }
}
