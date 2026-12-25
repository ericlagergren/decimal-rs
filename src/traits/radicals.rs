//! Inherent cube roots and Euclidean lengths for bounded numbers.
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Rounding,
    Scaled96, Scaled128, Scaled256, Status, reduction::length, traits::decompose::formats,
};
/// Narrow coefficients need 40 digits, including a guard. A wide
/// coefficient can occupy 77 places before its guard digit.
macro_rules! root_methods {
    (@cube ieee) => {
        /// Real cube root, rounded once with ties to even.
        pub const fn cbrt(self)->Self {
            self.cbrt_round(Rounding::HalfEven).0
        }
        /// Real cube root with explicit rounding and IEEE conditions.
        pub const fn cbrt_round(self,mode:Rounding)->(Self,Status) {
            if self.is_nan(){return self.sqrt_round(mode);}
            if self.is_infinite(){return (self,Status::EMPTY);}
            Self::reduction_round(self.fields().wide().cbrt(Self::ROOT_PRECISION),mode)
        }
        /// Real cube root with the generic signature.
        ///
        /// # Errors
        ///
        /// IEEE diagnostics are returned in `Ok`.
        pub const fn try_cbrt(&self)->Result<Self,ConversionError>{Ok(self.cbrt())}
    };
    (@cube $kind:ident) => {
        /// Real cube root with explicit rounding.
        ///
        /// # Errors
        ///
        /// Rejects unrepresentable results.
        pub const fn try_cbrt_round(&self,mode:Rounding)->Result<Self,ConversionError> {
            let Some(x)=self.finite_value() else {return Err(ConversionError::NonFinite)};
            Self::fit(x.cbrt(Self::ROOT_PRECISION),Some(mode))
        }
        /// Real cube root rounded once, ties to even.
        ///
        /// # Errors
        ///
        /// Rejects unrepresentable results.
        pub const fn try_cbrt(&self)->Result<Self,ConversionError>{
            self.try_cbrt_round(Rounding::HalfEven)
        }
    };
    (@precision Fixed256) => {77};
    (@precision Numeric) => {77};
    (@precision Scaled256) => {77};
    (@precision Bid256) => {77};
    (@precision Dpd256) => {77};
    (@precision $t:ident) => {40};
    (@impl ieee, $name:ident,$round:ident,$checked:ident,$directed:ident,$($arg:ident),+) => {
        /// Euclidean length, rounded once to nearest with ties to even.
        pub const fn $name(self,$($arg:Self),+) -> Self {
            self.$round($($arg,)+Rounding::HalfEven).0
        }
        /// Euclidean length with explicit rounding and IEEE conditions.
        /// A signaling NaN takes precedence over infinity, then a quiet NaN.
        pub const fn $round(self,$($arg:Self,)+mode:Rounding) -> (Self,Status) {
            let mut xs:&[Self]=&[self,$($arg),+];
            let mut infinite=false;
            let mut quiet=None;
            while let [v,rest @ ..]=xs {
                if v.is_signaling(){return v.sqrt_round(mode);}
                if v.is_infinite(){infinite=true;}
                if v.is_nan() && quiet.is_none(){quiet=Some(*v);}
                xs=rest;
            }
            if infinite{return (Self::INFINITY,Status::EMPTY);}
            if let Some(x)=quiet{return x.sqrt_round(mode);}
            let v=length(&[self.fields().wide(),$($arg.fields().wide()),+],Self::ROOT_PRECISION);
            Self::reduction_round(v,mode)
        }
        /// Euclidean length with the generic signature.
        ///
        /// # Errors
        ///
        /// IEEE diagnostics are returned in `Ok`.
        pub const fn $checked(&self,$($arg:&Self),+) -> Result<Self,ConversionError> {
            Ok(self.$name($(*$arg),+))
        }
    };
    (@impl $kind:ident,$name:ident,$round:ident,$checked:ident,$directed:ident,$($arg:ident),+) => {
        /// Euclidean length rounded once, ties to even.
        ///
        /// # Errors
        ///
        /// Rejects an unrepresentable result.
        pub const fn $checked(&self,$($arg:&Self),+) -> Result<Self,ConversionError> {
            self.$directed($($arg,)+Rounding::HalfEven)
        }
        /// Euclidean length with explicit rounding.
        ///
        /// # Errors
        ///
        /// Rejects an unrepresentable result.
        pub const fn $directed(&self,$($arg:&Self,)+mode:Rounding) -> Result<Self,ConversionError> {
            let Some(x)=self.finite_value() else {return Err(ConversionError::NonFinite)};
            $(let Some($arg)=$arg.finite_value() else {return Err(ConversionError::NonFinite)};)+
            Self::fit(length(&[x,$($arg),+],Self::ROOT_PRECISION),Some(mode))
        }
    };
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Number of digits to retain before final rounding.
            const ROOT_PRECISION:i64=root_methods!(@precision $t);
            root_methods!(@cube $kind);
            root_methods!(@impl $kind,hypot,hypot_round,try_hypot,try_hypot_round,y);
            root_methods!(@impl $kind,hypot3,hypot3_round,try_hypot3,try_hypot3_round,y,z);
        }
    };
}
formats!(root_methods);
