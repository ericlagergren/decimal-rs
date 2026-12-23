//! Mixed-scale fixed arithmetic. All input magnitudes are at most 2^255.
//! Keep the full product through division, then narrow at the final scale.

use core::cmp::Ordering;

use super::{Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric};
use crate::{
    ConversionError, Rounding,
    bounded::{Value, Wide, ten},
};

/// Expand only representable powers. Both arguments to division are nonzero.
fn shift(m: Wide, places: i64) -> Option<Wide> {
    if places > 154 {
        None
    } else if places == 0 {
        Some(m)
    } else {
        m.checked_mul(ten(places as usize))
    }
}

/// Compute the integer coefficient directly at the requested scale.
/// The numerator may be a full product. If expansion of that product
/// overflows, dividing by at most 2^255 cannot bring it into range.
/// If the denominator overflows, even 2^510 is below half a unit.
fn ratio(a: Value, b: Value, out: i16, mode: Rounding) -> Result<Value, ConversionError> {
    if b.m.is_zero() {
        return Err(ConversionError::DivisionByZero);
    }
    let e = -i64::from(out);
    if a.m.is_zero() {
        return Ok(Value::new(false, Wide::ZERO, e));
    }
    let neg = a.neg ^ b.neg;
    let k = a.e - b.e - e;
    let n = shift(a.m, k.max(0)).ok_or(ConversionError::Range)?;
    let (mut q, lost, half) = if let Some(d) = shift(b.m, (-k).max(0)) {
        let (q, r) = n.div_rem(d);
        (q, !r.is_zero(), r.cmp(&(d - r)))
    } else {
        (Wide::ZERO, true, Ordering::Less)
    };
    if lost && mode.increment(neg, (q % Wide::from(10)).wrapping_to(), half) {
        q = q.checked_add(Wide::ONE).ok_or(ConversionError::Range)?;
    }
    Ok(Value::new(neg, q, e))
}

/// The product of two signed 256-bit magnitudes is at most 2^510.
pub(super) fn product(a: Value, b: Value) -> Value {
    Value::new(a.neg ^ b.neg, a.m * b.m, a.e + b.e)
}

impl<const S: i16> Fixed256<S> {
    /// Fixed256 already exposes a full-width operand.
    const fn mixed_term(self) -> Value {
        self.fields()
    }
}

/// Generate the same methods for the four compact layouts and Fixed256.
macro_rules! mixed {
    ($ty:ident $(<$p:ident>)?) => {
        impl<$(const $p:i16,)?const S:i16> $ty<$($p,)?S> $(where (): crate::NumericPrecision<$p>)? {
            /// Change scale with a single rounding operation.
            ///
            /// # Errors
            ///
            /// Returns a range error if the rounded coefficient cannot fit.
            pub const fn checked_rescale<const OUT: i16>(
                self,
                mode: Rounding,
            ) -> Result<$ty<$($p,)?OUT>, ConversionError> {
                $ty::fit(self.mixed_term(), Some(mode))
            }

            /// Change scale without discarding any nonzero digit.
            ///
            /// # Errors
            ///
            /// Rejects inexact conversions and overflow.
            pub const fn rescale_exact<const OUT: i16>(self) -> Result<$ty<$($p,)?OUT>, ConversionError> {
                $ty::fit(self.mixed_term(), None)
            }

            /// Evaluate a mixed-scale product in constant expressions.
            ///
            /// # Errors
            ///
            /// Rejects overflow after rounding at the output scale.
            pub const fn const_mul_to<const B:i16, const OUT:i16>(
                self, rhs: $ty<$($p,)?B>, mode: Rounding,
            ) -> Result<$ty<$($p,)?OUT>,ConversionError> {
                $ty::fit(super::products::product(self.mixed_term(),rhs.mixed_term()),Some(mode))
            }

            /// Multiply at full width, then round directly to the output scale.
            ///
            /// # Errors
            ///
            /// Rejects overflow of the final coefficient.
            pub fn checked_mul_to<const B: i16, const OUT: i16>(
                self,
                rhs: $ty<$($p,)?B>,
                mode: Rounding,
            ) -> Result<$ty<$($p,)?OUT>, ConversionError> {
                $ty::fit(product(self.mixed_term(), rhs.mixed_term()), Some(mode))
            }

            /// Divide and round once to the output scale.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor and overflow of the final coefficient.
            pub fn checked_div_to<const B: i16, const OUT: i16>(
                self,
                rhs: $ty<$($p,)?B>,
                mode: Rounding,
            ) -> Result<$ty<$($p,)?OUT>, ConversionError> {
                $ty::fit(ratio(self.mixed_term(), rhs.mixed_term(), OUT, mode)?, None)
            }

            /// Compute `self * factor / divisor` without rounding the intermediate product.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor and overflow of the final coefficient.
            pub fn checked_mul_div_to<const B: i16, const C: i16, const OUT: i16>(
                self,
                factor: $ty<$($p,)?B>,
                divisor: $ty<$($p,)?C>,
                mode: Rounding,
            ) -> Result<$ty<$($p,)?OUT>, ConversionError> {
                let n = product(self.mixed_term(), factor.mixed_term());
                $ty::fit(ratio(n, divisor.mixed_term(), OUT, mode)?, None)
            }

            /// Round to a multiple of a positive step. Ties use the parity of
            /// the step count. For example, a step of 0.05 rounds 1.03 to 1.05.
            ///
            /// # Errors
            ///
            /// Rejects nonpositive increments and overflow.
            pub fn checked_round_to_increment(
                self,
                step: Self,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                let unit = step.mixed_term();
                if unit.neg || unit.m.is_zero() {
                    return Err(ConversionError::Invalid);
                }
                let count = ratio(self.mixed_term(), unit, 0, mode)?;
                Self::fit(product(count, unit), None)
            }
        }
    };
}

mixed!(Fixed32);
mixed!(Fixed64);
mixed!(Fixed96);
mixed!(Fixed128);
mixed!(Fixed256);

mixed!(Numeric<P>);
