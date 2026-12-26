//! A borrowed coefficient slice for repeated evaluation and root searches.
//!
//! Coefficients run from the highest power to the constant term. Evaluation,
//! derivatives and bracketing delegate to the same traits as direct slice calls.

use crate::{
    ConversionError, DecimalClassify, DecimalPolynomial, DecimalPolynomialRoot, RootBracket,
    Rounding,
};

/// An allocation-free view of descending coefficients. The empty slice is zero.
/// Leading zeros are retained so evaluation preserves the supplied rounding steps.
///
/// ```
/// use numkit::{Polynomial, d64};
/// let coefficients = [d64::ONE, d64::ZERO, -d64::ONE];
/// let p = Polynomial::new(&coefficients);
/// assert_eq!(p.degree(), Some(2));
/// assert_eq!(p.evaluate(&d64::ONE)?, d64::ZERO);
/// # Ok::<(), numkit::ConversionError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Polynomial<'a, T> {
    /// Original coefficients, including leading zeros.
    coefficients: &'a [T],
}

impl<'a, T> Polynomial<'a, T> {
    /// Borrow coefficients in descending order, e.g. `[2, 0, 1]` for 2x² + 1.
    pub const fn new(coefficients: &'a [T]) -> Self {
        Self { coefficients }
    }

    /// The original slice, without normalization.
    pub const fn coefficients(&self) -> &'a [T] {
        self.coefficients
    }

    /// Highest power with a nonzero coefficient, or `None` for zero.
    /// Nonfinite coefficients count as nonzero.
    pub fn degree(&self) -> Option<usize>
    where
        T: DecimalClassify,
    {
        self.coefficients.iter().rev().rposition(|c| !c.is_zero())
    }

    /// Bisect a sign change using the endpoint type's root solver.
    ///
    /// # Errors
    ///
    /// Propagates invalid brackets, inconclusive endpoint signs and range errors.
    pub fn root(&self, lower: T, upper: T, limit: u32) -> Result<RootBracket<T>, ConversionError>
    where
        T: DecimalPolynomialRoot,
    {
        T::try_polyroot(self.coefficients, lower, upper, limit)
    }
}

impl<T: DecimalPolynomial> Polynomial<'_, T> {
    /// Evaluate using fused Horner steps with the type's default precision.
    ///
    /// # Errors
    ///
    /// A fixed-point intermediate can overflow.
    pub fn evaluate(&self, x: &T) -> Result<T, ConversionError> {
        x.try_polyval(self.coefficients)
    }

    /// Round each fused Horner step in the supplied direction.
    ///
    /// # Errors
    ///
    /// A fixed-point intermediate can overflow.
    pub fn evaluate_round(&self, x: &T, mode: Rounding) -> Result<T, ConversionError> {
        x.try_polyval_round(self.coefficients, mode)
    }

    /// Evaluate both the polynomial and its first derivative in one pass.
    ///
    /// # Errors
    ///
    /// Either recurrence can overflow for fixed-point coefficients.
    pub fn evaluate_with_derivative(&self, x: &T) -> Result<(T, T), ConversionError> {
        x.try_polyval_with_derivative(self.coefficients)
    }

    /// Round the value and derivative recurrences in the supplied direction.
    ///
    /// # Errors
    ///
    /// Either recurrence can overflow for fixed-point coefficients.
    pub fn evaluate_with_derivative_round(
        &self,
        x: &T,
        mode: Rounding,
    ) -> Result<(T, T), ConversionError> {
        x.try_polyval_with_derivative_round(self.coefficients, mode)
    }
}
