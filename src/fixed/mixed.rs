//! Mixed-scale fixed arithmetic. All input magnitudes are at most 2^255.
//! Keep the full product through division, then narrow at the final scale.

use super::{
    Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, kernel::ratio, products::product,
};
use crate::{ConversionError, Rounding, bounded::Value};

impl<const S: i16> Fixed256<S> {
    /// Fixed256 already exposes a full-width operand.
    pub(super) const fn mixed_term(self) -> Value {
        self.fields()
    }
}

/// Generate the same methods for the four compact layouts and Fixed256.
macro_rules! mixed {
    ($ty:ident $(<$p:ident>)?) => {
        impl<$(const $p:i16,)?const S:i16> $ty<$($p,)?S> $(where (): crate::NumericPrecision<$p>)? {
            /// Round a quotient to the declared scale in a constant expression.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor or overflow.
            pub const fn const_div(self,b:Self,mode:Rounding)->Result<Self,ConversionError>{
                self.checked_div_to(b,mode)
            }

            /// Divide without dropping any nonzero digits.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor, inexactness or overflow.
            pub const fn checked_div_exact(self,b:Self)->Result<Self,ConversionError>{
                match ratio(self.mixed_term(),b.mixed_term(),S,None){
                    Ok(q)=>Self::fit(q,None),Err(e)=>Err(e)
                }
            }

            /// Multiply exactly at the declared scale.
            ///
            /// # Errors
            ///
            /// Rejects a fractional coefficient or overflow.
            pub const fn checked_mul_exact(self,b:Self)->Result<Self,ConversionError>{
                Self::fit(product(self.mixed_term(),b.mixed_term()),None)
            }

            /// Signed remainder of truncating division, independent of quotient overflow.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor.
            pub const fn const_rem(self,b:Self)->Result<Self,ConversionError>{
                match crate::integer::truncating(self.mixed_term(),b.mixed_term()).1 {
                    Ok(r)=>Self::fit(r,None),Err(e)=>Err(e)
                }
            }

            /// Evaluate mixed-scale division with one rounding in a constant expression.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor or overflow.
            pub const fn const_div_to<const B:i16,const OUT:i16>(self,b:$ty<$($p,)?B>,mode:Rounding)->Result<$ty<$($p,)?OUT>,ConversionError>{
                self.checked_div_to(b,mode)
            }

            /// Multiply and divide in a constant expression without rounding the product.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor or overflow.
            pub const fn const_mul_div_to<const B:i16,const C:i16,const OUT:i16>(
                self,b:$ty<$($p,)?B>,d:$ty<$($p,)?C>,mode:Rounding,
            )->Result<$ty<$($p,)?OUT>,ConversionError>{
                self.checked_mul_div_to(b,d,mode)
            }

            /// Round to a positive increment, with ties using the step count.
            ///
            /// # Errors
            ///
            /// Rejects a nonpositive step or overflow.
            pub const fn const_round_to_increment(self,step:Self,mode:Rounding)->Result<Self,ConversionError>{
                self.checked_round_to_increment(step,mode)
            }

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
                self.checked_mul_to(rhs,mode)
            }

            /// Compute `self * factor / divisor` without rounding the intermediate product.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor and overflow of the final coefficient.
            pub const fn checked_mul_div_to<const B: i16, const C: i16, const OUT: i16>(
                self,
                factor: $ty<$($p,)?B>,
                divisor: $ty<$($p,)?C>,
                mode: Rounding,
            ) -> Result<$ty<$($p,)?OUT>, ConversionError> {
                let n = product(self.mixed_term(), factor.mixed_term());
                match ratio(n, divisor.mixed_term(), OUT, Some(mode)) {
                    Ok(q) => $ty::fit(q, None),
                    Err(e) => Err(e),
                }
            }

            /// Round to a multiple of a positive step. Ties use the parity of
            /// the step count. For example, a step of 0.05 rounds 1.03 to 1.05.
            ///
            /// # Errors
            ///
            /// Rejects nonpositive increments and overflow.
            pub const fn checked_round_to_increment(
                self,
                step: Self,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                let unit = step.mixed_term();
                if unit.neg || unit.exact_zero() {
                    return Err(ConversionError::Invalid);
                }
                match ratio(self.mixed_term(), unit, 0, Some(mode)) {
                    Ok(count) => Self::fit(product(count, unit), None),
                    Err(e) => Err(e),
                }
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
