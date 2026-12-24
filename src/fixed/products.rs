//! Fixed-point products. The const paths reuse the exact product and
//! destination rounding kernels used by fused and mixed-scale arithmetic.
use super::{
    Compact64, DotNetDecimal, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
    kernel::{self, Shift},
};
use crate::{
    ConversionError, Rounding,
    bounded::{Value, product_256},
};

/// Each magnitude is at most 2^255, so the exact product fits 512 bits.
pub(super) const fn product(a: Value, b: Value) -> Value {
    Value::new(a.neg ^ b.neg, product_256(a.m, b.m), a.e + b.e)
}

/// Compute the full aligned numerator if it fits. A missing result
/// requests a wide retry. Only the rounded result can be out of range.
#[inline]
const fn short(
    a: i128,
    b: i128,
    c: i128,
    d: i128,
    mode: Rounding,
) -> Option<Result<i128, ConversionError>> {
    let (Some(p), Some(q)) = (a.checked_mul(b), c.checked_mul(d)) else {
        return None;
    };
    let Some(sum) = p.checked_add(q) else {
        return None;
    };
    let Some(m) = crate::midpoint::rounded_div(sum.unsigned_abs(), d as u128, sum < 0, mode) else {
        return Some(Err(ConversionError::Range));
    };
    Some(super::signed(m, sum < 0))
}

/// Compact formats try a native multiply-add at a static scale first.
macro_rules! compact {
    ($t:ident $(<$s:ident>)?, $op:ident) => {
        impl$(<const $s:i16>)? $t$(<$s>)? {
            /// Multiply and add, rounding once after cancellation.
            ///
            /// # Errors
            ///
            /// Rejects an unrepresentable result.
            #[inline]
            pub const fn checked_mul_add(self, b: Self, c: Self, mode: Rounding) -> Result<Self, ConversionError> {
                $(
                    if $s >= 0 && let Some(d) = 10i128.checked_pow($s as u32)
                        && let Some(n) = short(self.raw() as i128,b.raw() as i128,c.raw() as i128,d,mode)
                    {
                        return match n {Ok(n)=>Self::narrow(n),Err(e)=>Err(e)};
                    }
                )?
                self.long_fma(b, c, mode)
            }
            /// Fuse on limbs, or in the general code if the result might not fit.
            const fn long_fma(self, b: Self, c: Self, mode: Rounding) -> Result<Self, ConversionError> {
                if let Some(z) = self.fitted_fma(b, c, mode) {
                    return Ok(z);
                }
                let v = self.fields().product_plus(b.fields(), c.fields(), mode);
                Self::fit(v, Some(mode))
            }
            /// Constant-evaluable multiply-add with one final rounding.
            ///
            /// # Errors
            ///
            /// Rejects overflow of the final result.
            pub const fn const_mul_add(self, b: Self, c: Self, mode: Rounding) -> Result<Self, ConversionError> {
                self.checked_mul_add(b, c, mode)
            }
            /// Multiply with explicit rounding in constant expressions.
            ///
            /// # Errors
            ///
            /// Rejects overflow.
            pub const fn const_mul(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
                self.$op(b, mode)
            }
        }
    };
}
compact!(Fixed32<S>, checked_mul);
compact!(Fixed64<S>, checked_mul);
compact!(Fixed96<S>, checked_mul);
compact!(Fixed128<S>, checked_mul);
compact!(Scaled96, checked_mul);
compact!(Scaled128, checked_mul);
compact!(Compact64, checked_mul);
compact!(DotNetDecimal, checked_mul_round);

/// One word is too narrow for the kernel, but nearly every sum fits i128.
macro_rules! one_word {
    ($t:ident) => {
        impl<const S: i16> $t<S> {
            /// Leave the rare wide sums to the general code.
            const fn fitted_fma(self, _: Self, _: Self, _: Rounding) -> Option<Self> {
                None
            }
        }
    };
}
one_word!(Fixed32);
one_word!(Fixed64);

/// Fuse in four limbs once a product exceeds i128.
macro_rules! two_words {
    ($t:ident) => {
        impl<const S: i16> $t<S> {
            /// None if the scale is negative or the result is out of range.
            const fn fitted_fma(self, b: Self, c: Self, mode: Rounding) -> Option<Self> {
                let (a, b, c) = (self.raw(), b.raw(), c.raw());
                let p = ((a < 0) != (b < 0), kernel::limbs(a), kernel::limbs(b));
                let shift = const { &Shift::<2>::new(S as i32) };
                match kernel::fused(p, (c < 0, kernel::limbs(c)), shift, mode) {
                    Some((neg, Ok(m))) => match super::signed(kernel::join(m), neg) {
                        Ok(n) => match Self::narrow(n) {
                            Ok(z) => Some(z),
                            Err(_) => None,
                        },
                        Err(_) => None,
                    },
                    _ => None,
                }
            }
        }
    };
}
two_words!(Fixed96);
two_words!(Fixed128);

/// Share final rounding with the runtime paths while using four-limb
/// multiplication in const contexts.
macro_rules! wide {
    ($t:ident $(<$s:ident>)?) => {
        impl$(<const $s:i16>)? $t$(<$s>)? {
            /// Constant-evaluable product with explicit rounding.
            ///
            /// # Errors
            ///
            /// Rejects overflow.
            pub const fn const_mul(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
                self.checked_mul(b,mode)
            }
            /// Constant-evaluable multiply-add with one final rounding.
            ///
            /// # Errors
            ///
            /// Rejects overflow of the final result.
            pub const fn const_mul_add(self, b: Self, c: Self, mode: Rounding) -> Result<Self, ConversionError> {
                self.checked_mul_add(b,c,mode)
            }
        }
    };
}
wide!(Fixed256<S>);
wide!(Scaled256);

impl<const P: i16, const S: i16> Numeric<P, S>
where
    (): crate::NumericPrecision<P>,
{
    /// Constant-evaluable product with explicit rounding.
    ///
    /// # Errors
    ///
    /// Rejects a rounded result outside the declared precision.
    pub const fn const_mul(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        self.checked_mul(b, mode)
    }
    /// Fuse before applying the declared precision constraint.
    ///
    /// # Errors
    ///
    /// Rejects a rounded result outside the declared precision.
    pub const fn const_mul_add(
        self,
        b: Self,
        c: Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        self.checked_mul_add(b, c, mode)
    }
}
