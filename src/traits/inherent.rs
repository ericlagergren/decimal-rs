//! Concrete entry points for the shared elementary function traits.

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Rounding,
    Scaled96, Scaled128, Scaled256, Status, elementary,
    traits::{decompose::formats, number::radians},
};

/// Keep one inventory for concrete methods on every representation.
#[cfg(feature = "alloc")]
macro_rules! forward {
    ($group:ident; $($name:ident $(($arg:ident:$ty:ty))?;)+) => {$(
        #[doc=concat!("See [`",stringify!($group),"::",stringify!($name),"`].")]
        ///
        /// # Errors
        ///
        /// Returns the same domain, range and precision errors as the trait.
        #[inline]
        pub fn $name(&self,$($arg:$ty)?) -> Result<Self,ConversionError>{
            <Self as $group>::$name(self,$($arg)?)
        }
    )+};
}

/// Concrete powers share the directed kernel and use nearest-even by default.
macro_rules! powers {
    ($($name:ident($arg:ident:$ty:ty) => $round:ident;)+) => {$(
        #[doc=concat!("See [`crate::DecimalExp::",stringify!($name),"`].")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite or out-of-range fixed-point results.
        pub const fn $name(&self,$arg:$ty)->Result<Self,ConversionError>{
            self.$round($arg,Rounding::HalfEven)
        }
    )+};
}

/// IEEE methods report unresolved interval rounding as a range error.
/// Fixed-point methods already use the checked result type.
macro_rules! checked {
    (@call ieee, $x:ident, $method:ident, $fixed:ident $(,$arg:ident)?) => {{
        let (v,flags)=$x.$method($(*$arg,)? Rounding::HalfEven);
        if flags.contains(Status::INSUFFICIENT_STORAGE) {Err(ConversionError::Range)} else {Ok(v)}
    }};
    (@call $kind:ident, $x:ident, $ieee:ident, $method:ident $(,$arg:ident)?) => {
        $x.$method($($arg,)? Rounding::HalfEven)
    };
    ($kind:ident; $($name:ident $(($arg:ident))? => $ieee:ident, $fixed:ident;)+) => {$(
        #[doc=concat!("Evaluate `",stringify!($name),"` with nearest-even rounding.")]
        ///
        /// # Errors
        ///
        /// Rejects unresolved rounding and unrepresentable fixed-point results.
        pub const fn $name(&self,$($arg:&Self)?)->Result<Self,ConversionError>{
            checked!(@call $kind,self,$ieee,$fixed $(,$arg)?)
        }
    )+};
}

/// Bind the radian calls to the same directed methods as generic code.
macro_rules! concrete {
    ([$($q:ident)?] $trig:ident,$pair:ident,$kind:ident) => {
        /// Sine in radians.
        /// # Errors
        /// Rejects unresolved or unrepresentable results.
        pub $($q)? fn try_sin(&self)->Result<Self,ConversionError>{checked!(@call $kind,self,sin_round,try_sin_round)}
        /// Cosine in radians.
        /// # Errors
        /// Rejects unresolved or unrepresentable results.
        pub $($q)? fn try_cos(&self)->Result<Self,ConversionError>{checked!(@call $kind,self,cos_round,try_cos_round)}
        /// Tangent in radians.
        /// # Errors
        /// Rejects unresolved or unrepresentable results.
        pub $($q)? fn try_tan(&self)->Result<Self,ConversionError>{checked!(@call $kind,self,tan_round,try_tan_round)}
        /// Sine and cosine after a shared reduction.
        /// # Errors
        /// Rejects unresolved or unrepresentable results.
        pub $($q)? fn try_sin_cos(&self)->Result<(Self,Self),ConversionError>{concrete!(@pair $kind,self)}
    };
    (@pair ieee,$x:ident)=>{{
        let ((s,sf),(c,cf))=$x.sin_cos_round(Rounding::HalfEven);
        if sf.contains(Status::INSUFFICIENT_STORAGE)||cf.contains(Status::INSUFFICIENT_STORAGE){
            Err(ConversionError::Range)
        }else{Ok((s,c))}
    }};
    (@pair $kind:ident,$x:ident)=>{$x.try_sin_cos_round(Rounding::HalfEven)};
}

/// Special functions use the common guarded approximation on bounded types.
macro_rules! special {
    ($($name:ident => $kernel:ident, $const_name:ident => $const_kernel:ident;)+)=>{$(
        #[doc=concat!("See [`crate::DecimalSpecial::",stringify!($name),"`]. For constant evaluation use [`Self::",stringify!($const_name),"`].")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite and out-of-range fixed-point results.
        pub fn $name(&self)->Result<Self,ConversionError>{
            Self::finish_math(elementary::$kernel(self.fields().elementary()),Rounding::HalfEven)
        }
        special!(@constant $const_name => $const_kernel, $name);
    )+};
    (@constant $entry:ident => $kernel:ident, $name:ident)=>{
        #[doc=concat!("See [`crate::DecimalSpecial::",stringify!($name),"`].")]
        /// The result uses guard digits without a correct-rounding guarantee.
        ///
        /// # Errors
        ///
        /// Rejects nonfinite and out-of-range fixed-point results.
        pub const fn $entry(&self)->Result<Self,ConversionError>{
            Self::finish_math(elementary::$kernel(self.fields().elementary()),Rounding::HalfEven)
        }
    };
}

/// Inherent entry points for bounded and arbitrary precision.
macro_rules! elementary_methods {
    (context) => {
        forward!(DecimalExp; try_pow(exponent:&Self); try_powi(exponent:i32); try_log(base:&Self);
            try_exp; try_exp2; try_exp_m1; try_ln; try_ln_1p; try_log2; try_log10;);
        forward!(DecimalHyperbolic; try_sinh; try_cosh; try_tanh; try_asinh; try_acosh; try_atanh;);
        forward!(DecimalTrig; try_asin; try_acos; try_atan; try_atan2(x:&Self););
        elementary_methods!(@other);
    };
    (bounded $t:ident $kind:ident) => {
        special!(
            try_erf => erf, const_try_erf => const_erf;
            try_erfc => erfc, const_try_erfc => const_erfc;
        );
        special!(@constant try_gamma => gamma, try_gamma);
        powers!(try_pow(exponent:&Self)=>try_pow_round; try_powi(exponent:i32)=>try_powi_round; try_log(base:&Self)=>try_log_round;);
        checked!($kind;
            try_exp => exp_round, try_exp_round;
            try_exp2 => exp2_round, try_exp2_round;
            try_exp_m1 => exp_m1_round, try_exp_m1_round;
            try_ln => ln_round, try_ln_round;
            try_ln_1p => ln_1p_round, try_ln_1p_round;
            try_log2 => log2_round, try_log2_round;
            try_log10 => log10_round, try_log10_round;
            try_asin => asin_round, try_asin_round;
            try_acos => acos_round, try_acos_round;
            try_atan => atan_round, try_atan_round;
            try_sinh => sinh_round, try_sinh_round;
            try_cosh => cosh_round, try_cosh_round;
            try_tanh => tanh_round, try_tanh_round;
            try_asinh => asinh_round, try_asinh_round;
            try_acosh => acosh_round, try_acosh_round;
            try_atanh => atanh_round, try_atanh_round;
            try_sin_pi => sin_pi_round, try_sin_pi_round;
            try_cos_pi => cos_pi_round, try_cos_pi_round;
            try_atan2(x) => polar_round, try_atan2_round;
        );
        radians!($t,concrete,$kind);
    };
    (@other) => {
        forward!(DecimalTrig; try_sin; try_cos; try_tan; try_sin_pi; try_cos_pi;);
        /// Sine and cosine of the same angle in radians.
        ///
        /// # Errors
        ///
        /// Returns the first error if either result cannot be represented.
        #[inline]
        pub fn try_sin_cos(&self) -> Result<(Self,Self),ConversionError>{
            <Self as DecimalTrig>::try_sin_cos(self)
        }
    };
}

/// Keep the unrounded constant until the destination scale is known.
macro_rules! constant {
    (ieee,$name:ident,$round:ident,$checked:ident,$directed:ident,$kernel:ident,$doc:literal) => {
        #[doc=$doc]
        pub const $name: Self = Self::$round(Rounding::HalfEven).0;
        #[doc=$doc]
        /// Returns the value and the IEEE rounding conditions.
        pub const fn $round(mode: Rounding) -> (Self, Status) {
            Self::reduction_round(elementary::$kernel(), mode)
        }
        #[doc=$doc]
        ///
        /// # Errors
        ///
        /// Always succeeds for IEEE formats.
        pub const fn $checked() -> Result<Self, ConversionError> {
            Ok(Self::$name)
        }
    };
    ($kind:ident,$name:ident,$round:ident,$checked:ident,$directed:ident,$kernel:ident,$doc:literal) => {
        #[doc=$doc]
        ///
        /// # Errors
        ///
        /// Rejects a constant outside the destination range.
        pub const fn $checked() -> Result<Self, ConversionError> {
            Self::$directed(Rounding::HalfEven)
        }
        #[doc=$doc]
        /// Rounds directly to the destination using the requested mode.
        ///
        /// # Errors
        ///
        /// Rejects a constant outside the destination range.
        pub const fn $directed(mode: Rounding) -> Result<Self, ConversionError> {
            Self::fit(elementary::$kernel(), Some(mode))
        }
    };
}

/// Use the same type list as the const decomposition and reduction APIs.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            elementary_methods!(bounded $t $kind);
            constant!($kind,PI,pi_round,try_pi,try_pi_round,pi,"Circle constant π.");
            constant!($kind,E,e_round,try_e,try_e_round,e,"Euler's number e.");
        }
    };
}
formats!(bounded);

#[cfg(feature = "alloc")]
impl crate::Decimal {
    elementary_methods!(context);
    forward!(DecimalSpecial; try_erf; try_erfc; try_gamma;);
    forward!(DecimalRoots; try_sqrt; try_cbrt; try_hypot(other:&Self););

    /// Three-dimensional length in the default context.
    ///
    /// # Errors
    ///
    /// Arithmetic diagnostics are represented in the returned value.
    pub fn try_hypot3(&self, y: &Self, z: &Self) -> Result<Self, ConversionError> {
        <Self as DecimalRoots>::try_hypot3(self, y, z)
    }
    /// Circle constant in the default context.
    ///
    /// # Errors
    ///
    /// Always succeeds with the default context.
    pub fn try_pi() -> Result<Self, ConversionError> {
        <Self as DecimalTrig>::try_pi()
    }
    /// Euler's number in the default context.
    ///
    /// # Errors
    ///
    /// Always succeeds with the default context.
    pub fn try_e() -> Result<Self, ConversionError> {
        <Self as DecimalExp>::try_e()
    }
}

#[cfg(feature = "alloc")]
use crate::{DecimalExp, DecimalHyperbolic, DecimalRoots, DecimalSpecial, DecimalTrig};

/// IEEE convenience methods discard conditions just like `sqrt`.
macro_rules! nearest {
    ($([$($qual:ident)?] $name:ident => $round:ident),+) => {$(
        #[doc=concat!("Nearest-even [`Self::",stringify!($round),"`], discarding status flags.")]
        /// Returns a quiet NaN if the rounding cannot be resolved.
        #[inline]
        pub $($qual)? fn $name(self)->Self {self.$round(Rounding::HalfEven).0}
    )+};
}

/// IEEE nearest-even radian methods.
macro_rules! plain {
    ([$($q:ident)?] $trig:ident,$pair:ident) => {
        nearest!([$($q)?] sin=>sin_round,[$($q)?] cos=>cos_round,[$($q)?] tan=>tan_round);
            /// Sine and cosine with one argument reduction, discarding status flags.
            #[inline]
            pub $($q)? fn sin_cos(self)->(Self,Self){
                let ((s,_),(c,_))=self.sin_cos_round(Rounding::HalfEven);
                (s,c)
            }
    };
}

/// Bind directly to the interval-checked methods on interchange words.
macro_rules! ieee {
    ($t:ident,ieee) => {
        impl $t {
            nearest!([const] exp=>exp_round,[const] exp2=>exp2_round,[const] exp_m1=>exp_m1_round,
                [const] ln=>ln_round,[const] ln_1p=>ln_1p_round,[const] log2=>log2_round,[const] log10=>log10_round,
                [const] asin=>asin_round,
                [const] acos=>acos_round,[const] atan=>atan_round,[const] sin_pi=>sin_pi_round,[const] cos_pi=>cos_pi_round,
                [const] sinh=>sinh_round,[const] cosh=>cosh_round,[const] tanh=>tanh_round,[const] asinh=>asinh_round,
                [const] acosh=>acosh_round,[const] atanh=>atanh_round);
            /// Nearest-even polar angle in radians, discarding status flags.
            #[inline]
            pub const fn atan2(self,x:Self)->Self { self.polar_round(x,Rounding::HalfEven).0 }
            /// Raise to a power with directed rounding and flags.
            ///
            /// The value and conditions follow the General Decimal Arithmetic
            /// specification. Exact and halfway results round correctly.
            /// Others are decided by guard digits, not by a certified bound.
            pub const fn pow_round(self,y:Self,mode:Rounding)->(Self,Status) {
                use elementary::Output;
                let (x,y)=(self.fields().elementary(),y.fields().elementary());
                let z=elementary::pow(x,y);
                let extra=elementary::power_status(&x,&y,&z);
                let (z,flags)=match z {
                    Output::Finite(v)=>Self::reduction_round(v,mode),
                    Output::Special(v)=>match Self::exact_wide(v) {
                        Ok(z)=>(z,Status::EMPTY),
                        Err(_)=>(Self::NAN,Status::EMPTY),
                    },
                    Output::Range=>(Self::NAN,Status::EMPTY),
                };
                // An exact fraction below the normal range still underflows.
                let under=if flags.contains(Status::SUBNORMAL)&&extra.contains(Status::INEXACT) {
                    Status::UNDERFLOW.0
                } else {0};
                (z,Status(flags.0|extra.0|under))
            }
            radians!($t,plain);
        }
    };
    ($($other:tt)*)=>{};
}
formats!(ieee);
