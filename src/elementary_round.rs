//! Round the existing elementary approximation at the destination.
//! No intermediate is converted through a different decimal type.

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Rounding,
    Scaled96, Scaled128, Scaled256,
    bounded::{Value, Wide, digits, scale_256},
    decompose::formats,
    elementary::{self, Output},
    interchange::Decoded,
    number::radians,
};

/// Near an exactly representable anchor, the sign of an omitted term
/// matters for directed modes. Put a witness three places beyond the
/// maximum coefficient length. This is below half the nearest spacing,
/// including at a power of ten.
const fn beside(v: Value, larger: bool) -> Output {
    let extra = 80 - digits(v.m);
    let m = scale_256(v.m, extra as u32);
    Output::Finite(Value::new(
        v.neg,
        if larger {
            m.wrapping_add(Wide::ONE)
        } else {
            m.wrapping_sub(Wide::ONE)
        },
        v.e - extra,
    ))
}

/// Known sides of the leading term for small arguments, and the
/// asymptote of tanh. The signs refer to magnitudes, not signed order.
#[derive(Clone, Copy)]
enum Limit {
    /// A correction toward zero, of relative order x².
    Smaller,
    /// A correction away from zero, of relative order x².
    Larger,
    /// The correction to x is positive.
    Expm1,
    /// The correction to x is negative.
    Log1p,
    /// Positive exponential near one.
    Exp,
    /// Cosine near one.
    Cos,
    /// Hyperbolic cosine near one.
    Cosh,
    /// Hyperbolic tangent tends to one from below.
    Tanh,
    /// No leading-term shortcut.
    Other,
}

impl Limit {
    /// Only perturb a nonzero argument where the correction is
    /// strictly smaller than the adjacent spacing of every format.
    const fn near(self, v: Value) -> Option<Output> {
        if v.exact_zero() {
            return None;
        }
        let adj = v.adjusted();
        let one = Value::new(false, Wide::ONE, 0);
        match self {
            Self::Tanh if adj >= 2 => Some(beside(Value { neg: v.neg, ..one }, false)),
            Self::Tanh | Self::Smaller if adj < -45 => Some(beside(v, false)),
            Self::Larger if adj < -45 => Some(beside(v, true)),
            Self::Cos if adj < -45 => Some(beside(one, false)),
            Self::Cosh if adj < -45 => Some(beside(one, true)),
            Self::Exp if adj < -80 => Some(beside(one, !v.neg)),
            Self::Expm1 if adj < -80 => Some(beside(v, !v.neg)),
            Self::Log1p if adj < -80 => Some(beside(v, v.neg)),
            _ => None,
        }
    }
}

/// Unary operations sharing the fixed-point destination finish.
macro_rules! unary {
    ($qual:tt $($name:ident => $kernel:ident $(($op:ident))?, $limit:ident;)+) => {
        $(unary!(@one $qual $name => $kernel $(($op))?, $limit);)+
    };
    (@one [$($qual:ident)?] $name:ident => $kernel:ident $(($op:ident))?, $limit:ident) => {
        #[doc=concat!("Round the computed approximation for `",stringify!($name),"` at the destination.")]
        /// The mode controls final rounding. This is not a certified interval bound.
        ///
        /// # Errors
        ///
        /// Rejects domain, range and argument reduction failures.
        pub $($qual)? fn $name(&self,mode:Rounding)->Result<Self,ConversionError>{
            if !matches!(mode,Rounding::HalfEven)
                && let Some(v)=self.finite_value()
                && let Some(z)=Limit::$limit.near(v){
                return Self::finish_math(z,mode);
            }
            let x=self.fields().elementary();
            if let Some(z)=Self::quick(elementary::plan::$kernel($(elementary::Trig::$op,)? &x),mode){return Ok(z);}
            Self::finish_math(elementary::$kernel($(elementary::Trig::$op,)? x),mode)
        }
    };
}

/// A pair propagates the first failed rounding just as the trait does.
macro_rules! directed {
    ([$($qual:ident)?] $trig:ident,$pair:ident) => {
        unary!([$($qual)?] try_sin_round=>$trig(Sin),Smaller;
            try_cos_round=>$trig(Cos),Cos; try_tan_round=>$trig(Tan),Larger;);
        /// Round both approximations after one shared angle reduction.
        ///
        /// # Errors
        ///
        /// Rejects a reduction failure or an unrepresentable component.
        pub $($qual)? fn try_sin_cos_round(&self,mode:Rounding)->Result<(Self,Self),ConversionError>{
            let (s,c)=if !matches!(mode,Rounding::HalfEven)
                && let Some(v)=self.finite_value()
                && v.adjusted() < -45 {
                (self.try_sin_round(mode),self.try_cos_round(mode))
            }else{
                let x=self.fields().elementary();
                if let (Some(s),Some(c))=(
                    Self::quick(elementary::plan::trig(elementary::Trig::Sin,&x),mode),
                    Self::quick(elementary::plan::trig(elementary::Trig::Cos,&x),mode),
                ){return Ok((s,c));}
                let (s,c)=elementary::$pair(x);
                (Self::finish_math(s,mode),Self::finish_math(c,mode))
            };
            match (s,c){(Ok(a),Ok(b))=>Ok((a,b)),(Err(e),_)|(_,Err(e))=>Err(e)}
        }
    };
}

/// General powers and arbitrary-base logarithms use the common guarded
/// backend for all bounded numbers, including both IEEE encodings.
macro_rules! methods {
    (@fixed $t:ident ieee)=>{};
    (@fixed $t:ident $kind:ident)=>{
        unary!([const]
            try_exp_round=>exp,Exp; try_exp2_round=>exp2,Exp;
            try_exp_m1_round=>exp_m1,Expm1; try_ln_round=>ln,Other;
            try_ln_1p_round=>ln_1p,Log1p; try_log2_round=>log2,Other;
            try_log10_round=>log10,Other;
        );
        radians!($t,directed);
        unary!([const]
            try_sin_pi_round=>sin_pi,Other; try_cos_pi_round=>cos_pi,Cos;
            try_asin_round=>asin,Larger;
            try_acos_round=>acos,Other; try_atan_round=>atan,Smaller;
            try_sinh_round=>sinh,Larger; try_cosh_round=>cosh,Cosh;
            try_tanh_round=>tanh,Tanh; try_asinh_round=>asinh,Smaller;
            try_acosh_round=>acosh,Other; try_atanh_round=>atanh,Larger;
        );
        /// Round the computed polar angle in radians at the destination.
        ///
        /// # Errors
        ///
        /// Rejects nonfinite or unrepresentable results.
        pub const fn try_atan2_round(&self,x:&Self,mode:Rounding)->Result<Self,ConversionError>{
            let (y,x)=(self.fields().elementary(),x.fields().elementary());
            if let Some(z)=Self::quick(elementary::plan::atan2(&y,&x),mode){return Ok(z);}
            Self::finish_math(elementary::atan2(y,x),mode)
        }
    };
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            methods!(@fixed $t $kind);
            /// Round the computed power at the destination.
            /// This is not a certified interval bound.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite or out-of-range fixed-point results.
            pub const fn try_pow_round(&self,y:&Self,mode:Rounding)->Result<Self,ConversionError>{
                let (x,y)=(self.fields().elementary(),y.fields().elementary());
                if let Some(z)=elementary::small_power(&x,&y,Self::POWER_DIGITS){
                    return Self::finish_math(elementary::Output::Finite(z),mode);
                }
                if let Some(z)=Self::quick(elementary::plan::pow(&x,&y),mode){return Ok(z);}
                if Self::power_exceeds(&x,&y){return Err(ConversionError::Range);}
                Self::finish_math(elementary::pow(x,y),mode)
            }
            /// Round an integer power without narrowing the exponent.
            /// This is not a certified interval bound.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite or out-of-range fixed-point results.
            pub const fn try_powi_round(&self,n:i32,mode:Rounding)->Result<Self,ConversionError>{
                let x=self.fields().elementary();
                let y=Decoded::finite(n<0,n.unsigned_abs() as u128,0).elementary();
                if let Some(z)=elementary::small_power(&x,&y,Self::POWER_DIGITS){
                    return Self::finish_math(elementary::Output::Finite(z),mode);
                }
                if let Some(z)=Self::quick(elementary::plan::pow(&x,&y),mode){return Ok(z);}
                if Self::power_exceeds(&x,&y){return Err(ConversionError::Range);}
                Self::finish_math(elementary::pow(x,y),mode)
            }
            /// Round the computed logarithm in the supplied base.
            /// This is not a certified interval bound.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite or out-of-range fixed-point results.
            pub const fn try_log_round(&self,base:&Self,mode:Rounding)->Result<Self,ConversionError>{
                let (x,b)=(self.fields().elementary(),base.fields().elementary());
                if let Some(z)=Self::quick(elementary::plan::log_base(&x,&b),mode){return Ok(z);}
                Self::finish_math(elementary::log_base(x,b),mode)
            }
        }
    };
}
formats!(methods);
