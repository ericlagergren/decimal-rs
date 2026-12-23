//! Concrete entry points for the shared elementary function traits.

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalExp, DecimalHyperbolic,
    DecimalTrig, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96,
    Fixed128, Fixed256, Numeric, Rounding, Scaled96, Scaled128, Scaled256, Status,
    decompose::formats, elementary,
};

/// Keep one inventory for concrete methods on every representation.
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
        #[doc=concat!("See [`DecimalExp::",stringify!($name),"`].")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite or out-of-range fixed-point results.
        pub const fn $name(&self,$arg:$ty)->Result<Self,ConversionError>{
            self.$round($arg,Rounding::HalfEven)
        }
    )+};
}

/// Fixed-point approximations round once at the destination.
macro_rules! checked {
    ($($name:ident => $round:ident;)+) => {$(
        #[doc=concat!("Nearest-even [`Self::",stringify!($round),"`].")]
        ///
        /// # Errors
        ///
        /// Rejects domain and range errors.
        pub const fn $name(&self)->Result<Self,ConversionError>{
            self.$round(Rounding::HalfEven)
        }
    )+};
}

/// Inherent entry points for bounded and arbitrary precision.
macro_rules! elementary_methods {
    (context) => {
        forward!(DecimalExp; try_pow(exponent:&Self); try_powi(exponent:i32); try_log(base:&Self););
        elementary_methods!(@exp);
    };
    (bounded $kind:ident) => {
        powers!(try_pow(exponent:&Self)=>try_pow_round; try_powi(exponent:i32)=>try_powi_round; try_log(base:&Self)=>try_log_round;);
        elementary_methods!($kind);
    };
    (ieee) => {elementary_methods!(@exp);};
    ($kind:ident) => {
        checked!(try_exp=>try_exp_round; try_exp2=>try_exp2_round; try_exp_m1=>try_exp_m1_round;
            try_ln=>try_ln_round; try_ln_1p=>try_ln_1p_round; try_log2=>try_log2_round; try_log10=>try_log10_round;);
        elementary_methods!(@other);
    };
    (@exp) => {
        forward!(DecimalExp;
            try_exp; try_exp2;
            try_exp_m1; try_ln; try_ln_1p; try_log2; try_log10;
        );
        elementary_methods!(@other);
    };
    (@other) => {
        forward!(DecimalTrig;
            try_sin; try_cos; try_tan; try_sin_pi; try_cos_pi;
            try_asin; try_acos; try_atan; try_atan2(x:&Self);
        );
        forward!(DecimalHyperbolic;
            try_sinh; try_cosh; try_tanh; try_asinh; try_acosh; try_atanh;
        );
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
            elementary_methods!(bounded $kind);
            constant!($kind,PI,pi_round,try_pi,try_pi_round,pi,"Circle constant π.");
            constant!($kind,E,e_round,try_e,try_e_round,e,"Euler's number e.");
        }
    };
}
formats!(bounded);

#[cfg(feature = "alloc")]
impl crate::Decimal {
    elementary_methods!(context);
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
use crate::DecimalRoots;

/// IEEE convenience methods discard conditions just like `sqrt`.
macro_rules! nearest {
    ($($name:ident => $round:ident),+) => {$(
        #[doc=concat!("Nearest-even [`Self::",stringify!($round),"`], discarding status flags.")]
        /// Returns a quiet NaN if the rounding cannot be resolved.
        #[inline]
        pub fn $name(self)->Self {self.$round(Rounding::HalfEven).0}
    )+};
}

/// Bind directly to the interval-checked methods on interchange words.
macro_rules! ieee {
    ($t:ident,ieee) => {
        impl $t {
            nearest!(exp=>exp_round,exp2=>exp2_round,exp_m1=>exp_m1_round,
                ln=>ln_round,ln_1p=>ln_1p_round,log2=>log2_round,log10=>log10_round,
                sin=>sin_round,cos=>cos_round,tan=>tan_round,asin=>asin_round,
                acos=>acos_round,atan=>atan_round,sin_pi=>sin_pi_round,cos_pi=>cos_pi_round,
                sinh=>sinh_round,cosh=>cosh_round,tanh=>tanh_round,asinh=>asinh_round,
                acosh=>acosh_round,atanh=>atanh_round);
            /// Nearest-even polar angle in radians, discarding status flags.
            #[inline]
            pub fn atan2(self,x:Self)->Self { self.atan2_round(x,Rounding::HalfEven).0 }
            /// Sine and cosine with one argument reduction, discarding status flags.
            #[inline]
            pub fn sin_cos(self)->(Self,Self){
                let ((s,_),(c,_))=self.sin_cos_round(Rounding::HalfEven);
                (s,c)
            }
        }
    };
    ($($other:tt)*)=>{};
}
formats!(ieee);
