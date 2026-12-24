//! Fixed-point products. The const paths reuse the exact product and
//! destination rounding kernels used by fused and mixed-scale arithmetic.
use super::{
    Compact64, DotNetDecimal, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
};
use crate::{
    ConversionError, DecimalFixed, Rounding,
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

/// Compact formats share one guarded alignment. Keep the fast native
/// multiply-add in the runtime path for statically scaled inputs.
macro_rules! compact {
    ($t:ident $(<$s:ident>)? $(, $qual:ident, $op:ident)?) => {
        impl$(<const $s:i16>)? $t$(<$s>)? {
            /// Multiply and add, rounding once after cancellation.
            ///
            /// # Errors
            ///
            /// Rejects an unrepresentable result.
            pub $($qual)? fn checked_mul_add(self, b: Self, c: Self, mode: Rounding) -> Result<Self, ConversionError> {
                compact!(@call self, b, c, mode $(, $s)?)
            }
            /// Constant-evaluable multiply-add with one final rounding.
            ///
            /// # Errors
            ///
            /// Rejects overflow of the final result.
            pub const fn const_mul_add(self, b: Self, c: Self, mode: Rounding) -> Result<Self, ConversionError> {
                $(
                    if $s >= 0 && let Some(d) = 10i128.checked_pow($s as u32)
                        && let Some(n) = short(self.raw() as i128,b.raw() as i128,c.raw() as i128,d,mode)
                    {
                        return match n {Ok(n)=>Self::narrow(n),Err(e)=>Err(e)};
                    }
                )?
                let v = self.fields().product_plus(b.fields(), c.fields(), mode);
                Self::fit(v, Some(mode))
            }
            /// Multiply with explicit rounding in constant expressions.
            ///
            /// # Errors
            ///
            /// Rejects overflow.
            pub const fn const_mul(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
                compact!(@product self, b, mode $(, $op)?)
            }
        }
    };
    (@product $a:ident,$b:ident,$r:ident,$op:ident) => { $a.$op($b,$r) };
    (@product $a:ident,$b:ident,$r:ident) => {
        Self::fit(Value::product($a.fields(), $b.fields()), Some($r))
    };
    (@call $a:ident,$b:ident,$c:ident,$r:ident,$s:ident) => { $a.try_mul_add_round(&$b,&$c,$r) };
    (@call $a:ident,$b:ident,$c:ident,$r:ident) => { $a.const_mul_add($b,$c,$r) };
}
compact!(Fixed32<S>);
compact!(Fixed64<S>);
compact!(Fixed96<S>);
compact!(Fixed128<S>);
compact!(Scaled96, const, checked_mul);
compact!(Scaled128, const, checked_mul);
compact!(Compact64, const, checked_mul);
compact!(DotNetDecimal, const, checked_mul_round);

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
                wide!(@product self,b,mode $(,$s)?)
            }
            /// Constant-evaluable multiply-add with one final rounding.
            ///
            /// # Errors
            ///
            /// Rejects overflow of the final result.
            pub const fn const_mul_add(self, b: Self, c: Self, mode: Rounding) -> Result<Self, ConversionError> {
                let p=product(self.fields(),b.fields());
                wide!(@finish p,c,mode $(,$s)?)
            }
        }
    };
    (@product $a:ident,$b:ident,$mode:ident,$s:ident) => {
        Self::fit(product($a.fields(),$b.fields()),Some($mode))
    };
    (@product $a:ident,$b:ident,$mode:ident) => { $a.checked_mul($b,$mode) };
    (@finish $p:ident,$c:ident,$mode:ident,$s:ident) => {
        Self::finish_at($p,$c,Some($mode),$s as i32)
    };
    (@finish $p:ident,$c:ident,$mode:ident) => {
        Self::fit(super::fused_sum($p,$c.fields(), false),Some($mode))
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
        self.const_mul_add(b, Self::ZERO, mode)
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
        if Self::SMALL_FMA {
            return self.small_fma(b, c, mode);
        }
        if P <= 38 {
            return match self
                .fixed128()
                .const_mul_add(b.fixed128(), c.fixed128(), mode)
            {
                Ok(x) => Self::from_i128(x.raw()),
                Err(e) => Err(e),
            };
        }
        match self
            .into_fixed()
            .const_mul_add(b.into_fixed(), c.into_fixed(), mode)
        {
            Ok(x) => Self::from_raw(x.raw()),
            Err(e) => Err(e),
        }
    }
}
