//! Horner evaluation with an optional simultaneous first derivative.

use core::convert::Infallible;

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalFixed,
    DecimalInterchange, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64,
    Fixed96, Fixed128, Fixed256, InterchangeContext, Numeric, Rounding, Scaled96, Scaled128,
    Scaled256,
};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal};

/// Evaluate coefficients in descending degree order, so `[a,b,c]` means
/// `a*x² + b*x + c`. An empty slice represents zero. Each Horner step uses
/// a fused multiply-add, with one rounding per step. The derivative uses
/// the previous value before its update. Both results may accumulate error.
/// A NaN argument gives NaN even for a constant or an empty slice. Infinity
/// leaves them unchanged.
///
/// ```
/// use decimal::{DecimalPolynomial, Fixed64};
/// type T = Fixed64<2>;
/// let x = T::from_raw(150);
/// let coefficients = [200, -300, 100].map(T::from_raw);
/// let (value, slope) = x.try_polyval_with_derivative(&coefficients)?;
/// assert_eq!((value.raw(), slope.raw()), (100, 300));
/// # Ok::<(), decimal::ConversionError>(())
/// ```
pub trait DecimalPolynomial: Sized {
    /// Evaluate a polynomial with ties to even. Arbitrary precision uses
    /// unlimited arithmetic within the library's resource bounds.
    ///
    /// # Errors
    ///
    /// A fixed-point intermediate or result can overflow.
    fn try_polyval(&self, coefficients: &[Self]) -> Result<Self, ConversionError> {
        self.try_polyval_round(coefficients, Rounding::HalfEven)
    }

    /// Evaluate a polynomial and its first derivative with ties to even.
    ///
    /// # Errors
    ///
    /// A fixed-point intermediate or result can overflow in either recurrence.
    fn try_polyval_with_derivative(
        &self,
        coefficients: &[Self],
    ) -> Result<(Self, Self), ConversionError> {
        self.try_polyval_with_derivative_round(coefficients, Rounding::HalfEven)
    }

    /// Round each fused step in the requested direction.
    ///
    /// # Errors
    ///
    /// A fixed-point intermediate or result can overflow.
    fn try_polyval_round(
        &self,
        coefficients: &[Self],
        mode: Rounding,
    ) -> Result<Self, ConversionError>;

    /// Evaluate both recurrences with the given rounding direction.
    ///
    /// # Errors
    ///
    /// A fixed-point intermediate or result can overflow in either recurrence.
    fn try_polyval_with_derivative_round(
        &self,
        coefficients: &[Self],
        mode: Rounding,
    ) -> Result<(Self, Self), ConversionError>;
}

/// Seed directly from the leading coefficient. This avoids a spurious
/// 0*infinity and keeps the value-only path independent of slope overflow.
fn horner<const BOTH: bool, T: Clone, E>(
    coefficients: &[T],
    zero: T,
    mut step: impl FnMut(&T, &T) -> Result<T, E>,
) -> Result<(T, T), E> {
    let [lead, rest @ ..] = coefficients else {
        return Ok((zero.clone(), zero));
    };
    let [next, tail @ ..] = rest else {
        return Ok((lead.clone(), zero));
    };
    let mut value = step(lead, next)?;
    let mut slope = if BOTH { lead.clone() } else { zero };
    for c in tail {
        if BOTH {
            slope = step(&slope, &value)?;
        }
        value = step(&value, c)?;
    }
    Ok((value, slope))
}

impl InterchangeContext {
    /// Evaluate descending coefficients with one native FMA per degree.
    /// An empty slice gives zero. Conditions accumulate across steps.
    pub fn polyval<T: DecimalInterchange>(&mut self, x: T, coefficients: &[T]) -> T {
        self.polynomial::<false, T>(x, coefficients).0
    }

    /// Compute the value and first derivative together. Both contribute flags.
    pub fn polyval_with_derivative<T: DecimalInterchange>(
        &mut self,
        x: T,
        coefficients: &[T],
    ) -> (T, T) {
        self.polynomial::<true, T>(x, coefficients)
    }

    /// A coefficient that no step combined with x. Multiplication quiets
    /// a NaN in either one with native flags.
    fn constant<T: DecimalInterchange>(&mut self, x: T, c: T) -> T {
        self.mul(if x.is_nan() { x } else { T::ONE }, c)
    }

    /// The recurrence never reads x for a coefficient without a successor.
    fn polynomial<const BOTH: bool, T: DecimalInterchange>(
        &mut self,
        x: T,
        coefficients: &[T],
    ) -> (T, T) {
        let Ok((mut v, mut d)) =
            horner::<BOTH, _, Infallible>(coefficients, T::ZERO, |a, c| Ok(self.fma(*a, x, *c)));
        if coefficients.len() == 1 || coefficients.is_empty() && x.is_nan() {
            v = self.constant(x, v);
        }
        if BOTH && (coefficients.len() == 2 || coefficients.len() < 2 && x.is_nan()) {
            d = self.constant(x, d);
        }
        (v, d)
    }
}

#[cfg(feature = "alloc")]
impl Context {
    /// Evaluate descending coefficients, rounding each fused step in this
    /// context. An empty slice gives zero. A constant is rounded once.
    pub fn polyval(&mut self, x: &Decimal, coefficients: &[Decimal]) -> Decimal {
        self.polynomial::<false>(x, coefficients).0
    }

    /// Compute the value and first derivative together. Both contribute flags.
    pub fn polyval_with_derivative(
        &mut self,
        x: &Decimal,
        coefficients: &[Decimal],
    ) -> (Decimal, Decimal) {
        self.polynomial::<true>(x, coefficients)
    }

    /// Only unprocessed constants need a separate final rounding. The
    /// recurrence never reads x for them, so check it for a NaN.
    fn polynomial<const BOTH: bool>(
        &mut self,
        x: &Decimal,
        coefficients: &[Decimal],
    ) -> (Decimal, Decimal) {
        let Ok((mut v, mut d)) = horner::<BOTH, _, Infallible>(
            coefficients,
            Decimal::ZERO,
            |a, c| Ok(self.fma(a, x, c)),
        );
        if coefficients.len() < 2 {
            v = self.nan(&[x, &v]).unwrap_or_else(|| self.round(&v));
        }
        if BOTH && coefficients.len() < 3 {
            d = self.nan(&[x, &d]).unwrap_or_else(|| self.round(&d));
        }
        (v, d)
    }
}

/// Native IEEE flags are observable through InterchangeContext. Fixed
/// formats propagate errors from the selected checked FMA kernel.
macro_rules! dispatch {
    ($t:ident, ieee) => {
        impl DecimalPolynomial for $t {
            fn try_polyval_round(&self, c: &[Self], mode: Rounding) -> Result<Self, ConversionError> {
                Ok(InterchangeContext::new(mode).polyval(*self, c))
            }
            fn try_polyval_with_derivative_round(
                &self, c: &[Self], mode: Rounding,
            ) -> Result<(Self, Self), ConversionError> {
                Ok(InterchangeContext::new(mode).polyval_with_derivative(*self, c))
            }
        }
    };
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? DecimalPolynomial for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_polyval_round(&self, c: &[Self], mode: Rounding) -> Result<Self, ConversionError> {
                Ok(horner::<false, _, _>(c, Self::ZERO, |a, b| a.try_mul_add_round(self, b, mode))?.0)
            }
            fn try_polyval_with_derivative_round(
                &self, c: &[Self], mode: Rounding,
            ) -> Result<(Self, Self), ConversionError> {
                horner::<true, _, _>(c, Self::ZERO, |a, b| a.try_mul_add_round(self, b, mode))
            }
        }
    };
}
crate::traits::decompose::formats!(dispatch);

#[cfg(feature = "alloc")]
impl DecimalPolynomial for Decimal {
    fn try_polyval_round(&self, c: &[Self], mode: Rounding) -> Result<Self, ConversionError> {
        let mut cx = Context::UNLIMITED;
        cx.rounding = mode;
        Ok(cx.polyval(self, c))
    }
    fn try_polyval_with_derivative_round(
        &self,
        c: &[Self],
        mode: Rounding,
    ) -> Result<(Self, Self), ConversionError> {
        let mut cx = Context::UNLIMITED;
        cx.rounding = mode;
        Ok(cx.polyval_with_derivative(self, c))
    }
}
