//! Concrete and generic rounding share one operation per format family.
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalRound, DotNetDecimal,
    Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric,
    Rounding, Scaled96, Scaled128, Scaled256,
    bounded::{Value, Wide, last_digit, scale_256},
    decompose::formats,
};

/// Discard low digits once, preserving the midpoint and sticky tail.
pub(crate) const fn rounded_cut(v: Value, cut: i64, r: Rounding) -> (Wide, bool) {
    let (mut m, lost, half) = v.cut(cut);
    if lost && r.increment(v.neg, last_digit(m), half) {
        m = m.wrapping_add(Wide::ONE)
    }
    (m, lost)
}

/// Round a finite magnitude to a coarser quantum. The caller checks
/// scale expansion before converting back into the original storage.
const fn coarsen(v: Value, e: i64, r: Rounding) -> Value {
    let (q, _) = rounded_cut(v, e.saturating_sub(v.e), r);
    Value::new(v.neg, q, e)
}

/// Quantization changes a runtime scale, but a fixed scale only permits
/// rounding to a coarser quantum followed by exact re-expansion.
macro_rules! rounds {
    (@quantize ieee,$x:ident,$s:ident,$r:ident) => {Ok($x.quantize_round($s,$r).0)};
    (@quantize scaled,$x:ident,$s:ident,$r:ident) => {{
        if $s < i32::MIN as i64 || $s > i32::MAX as i64 {return Err(ConversionError::Range);}
        $x.rescale($s as i32,$r)
    }};
    (@quantize fixed,$x:ident,$s:ident,$r:ident) => {{
        let Some(v)=$x.finite_value() else {return Err(ConversionError::NonFinite)};
        let e=$s.saturating_neg();
        if e<=v.e {return Ok(*$x);}
        let z=coarsen(v,e,$r);
        if z.exact_zero(){return Ok(Self::ZERO);}
        if e>v.e+76{return Err(ConversionError::Range);}
        Self::fit(z,None)
    }};
    (@quantize dotnet,$x:ident,$s:ident,$r:ident) => {{
        let v=$x.fields().wide();
        let e=if $s>28 {-28} else {$s.saturating_neg()};
        if e==v.e {return Ok(*$x);}
        let z=if e<v.e {
            Value::new(v.neg,scale_256(v.m,(v.e-e) as u32),e)
        }else{coarsen(v,e,$r)};
        if e>28 && !z.exact_zero(){return Err(ConversionError::Range);}
        Self::fit(z,None)
    }};
    (@scaleb ieee,$x:ident,$p:ident,$r:ident) => {Ok($x.scaleb_round($p,$r).0)};
    (@scaleb $kind:ident,$x:ident,$p:ident,$r:ident) => {{
        let Some(mut v)=$x.finite_value() else {return Err(ConversionError::NonFinite)};
        v.e+=$p as i64;
        Self::fit(v,Some($r))
    }};
    (@integral ieee,$x:ident,$r:ident) => {Ok($x.round_to_int($r).0)};
    (@integral $kind:ident,$x:ident,$r:ident) => {{
        let Some(v)=$x.finite_value() else {return Err(ConversionError::NonFinite)};
        if v.e>=0 {Ok(*$x)}else{$x.try_quantize(0,$r)}
    }};
    (@short ieee) => {
        /// Greatest integer no greater than the operand.
        pub const fn floor(self)->Self{self.round_to_int(Rounding::Floor).0}
        /// Least integer no less than the operand.
        pub const fn ceil(self)->Self{self.round_to_int(Rounding::Ceiling).0}
        /// Discard the fractional part toward zero.
        pub const fn trunc(self)->Self{self.round_to_int(Rounding::Down).0}
    };
    (@short $kind:ident) => {};
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            rounds!(@short $kind);
            /// Round to the requested number of fractional places.
            ///
            /// # Errors
            ///
            /// Fixed-point results must fit the scale and coefficient.
            pub const fn try_quantize(&self,scale:i64,mode:Rounding)->Result<Self,ConversionError>{
                rounds!(@quantize $kind,self,scale,mode)
            }
            /// Multiply by a power of ten before rounding.
            ///
            /// # Errors
            ///
            /// Rejects unrepresentable fixed-point results.
            pub const fn try_scaleb(&self,power:i32,mode:Rounding)->Result<Self,ConversionError>{
                rounds!(@scaleb $kind,self,power,mode)
            }
            /// Round to an integer while preserving nonnegative exponents.
            ///
            /// # Errors
            ///
            /// Rejects unrepresentable fixed-point results.
            pub const fn try_round_to_int(&self,mode:Rounding)->Result<Self,ConversionError>{
                rounds!(@integral $kind,self,mode)
            }
            /// Round toward negative infinity.
            ///
            /// # Errors
            ///
            /// Rejects an integer below the destination minimum.
            pub const fn try_floor(&self)->Result<Self,ConversionError>{self.try_round_to_int(Rounding::Floor)}
            /// Round toward positive infinity.
            ///
            /// # Errors
            ///
            /// Rejects an integer above the destination maximum.
            pub const fn try_ceil(&self)->Result<Self,ConversionError>{self.try_round_to_int(Rounding::Ceiling)}
            /// Discard fractional digits toward zero.
            ///
            /// # Errors
            ///
            /// Propagates any integral conversion failure.
            pub const fn try_trunc(&self)->Result<Self,ConversionError>{self.try_round_to_int(Rounding::Down)}
        }
        impl$(<$(const $s:i16),+>)? DecimalRound for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_quantize(&self,scale:i64,mode:Rounding)->Result<Self,ConversionError>{self.try_quantize(scale,mode)}
            fn try_scaleb(&self,power:i32,mode:Rounding)->Result<Self,ConversionError>{self.try_scaleb(power,mode)}
            fn try_round_to_int(&self,mode:Rounding)->Result<Self,ConversionError>{self.try_round_to_int(mode)}
        }
    };
}
formats!(rounds);
