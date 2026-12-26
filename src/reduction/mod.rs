//! Finite slice statistics with a single final rounding.
//!
//! The bounded kernels can reread occupied exponent windows to limit storage.
//! The allocation-backed path aligns exact sums within the expansion budget.
//! Keep division and root extraction ahead of final rounding, especially for
//! a standard deviation whose variance would round to zero.

#[cfg(feature = "alloc")]
mod big;
#[cfg(feature = "alloc")]
pub(crate) use big::sum;
mod bins;

use bins::Bins;
pub(crate) use bins::stream_mean;
use total::{Total, ratio};

#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, InterchangeContext,
    Numeric, Rounding, Scaled96, Scaled128, Scaled256, Status,
    bounded::{Value, Wide},
    limbs::is_zero,
    traits::decompose::formats,
};

/// Result with conditions from only the final rounding.
type Rounded<T> = Result<(T, Status), ConversionError>;

/// Exact accumulation followed by one division and one final rounding.
/// All operands must be finite. An empty sample is invalid. Decimal
/// uses the default context for rounded calls and unlimited precision
/// for exact calls.
///
/// ```
/// use numkit::{Fixed64, Rounding};
/// type Cents = Fixed64<2>;
/// let xs = [Cents::from_raw(2), Cents::from_raw(3)];
/// assert_eq!(Cents::mean(&xs)?.raw(),2);
/// assert_eq!(Cents::mean_round(&xs,Rounding::Ceiling)?.0.raw(),3);
/// # Ok::<(),numkit::ConversionError>(())
/// ```
pub trait DecimalMean: Sized {
    /// Arithmetic mean with ties to even.
    ///
    /// # Errors
    ///
    /// Rejects empty or nonfinite samples and fixed-point overflow.
    fn try_mean(xs: &[Self]) -> Result<Self, ConversionError>;
    /// Arithmetic mean with explicit rounding and final flags.
    ///
    /// # Errors
    ///
    /// Rejects empty or nonfinite samples and fixed-point overflow.
    fn try_mean_round(xs: &[Self], mode: Rounding) -> Rounded<Self>;
    /// Arithmetic mean requiring an exact result.
    ///
    /// # Errors
    ///
    /// Also rejects nonterminating or unrepresentable results.
    fn try_mean_exact(xs: &[Self]) -> Result<Self, ConversionError>;
}

/// Forward concrete methods to generic callers.
macro_rules! forward {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?) => {
        impl$(<$(const $s:i16),+>)? DecimalMean for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_mean(xs:&[Self])->Result<Self,ConversionError>{Self::mean(xs)}
            fn try_mean_round(xs:&[Self],mode:Rounding)->Rounded<Self>{Self::mean_round(xs,mode)}
            fn try_mean_exact(xs:&[Self])->Result<Self,ConversionError>{Self::mean_exact(xs)}
        }
    };
}

/// Validate once, then replay only occupied windows, even for signed i32 scales.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Use the same final narrowing as finite arithmetic.
            pub(crate) const fn finish_reduction(v:Value,mode:Rounding)->Rounded<Self>{
                bounded!(@finish $kind,v,mode)
            }
            /// Arithmetic mean with ties to even.
            ///
            /// # Errors
            ///
            /// Rejects empty or nonfinite samples.
            pub const fn mean(xs:&[Self])->Result<Self,ConversionError>{
                match Self::mean_round(xs,Rounding::HalfEven) {
                    Ok((n,_))=>Ok(n),Err(e)=>Err(e)
                }
            }
            /// Arithmetic mean requiring an exactly representable result.
            ///
            /// # Errors
            ///
            /// Rejects empty or nonfinite samples and inexact results.
            pub const fn mean_exact(xs:&[Self])->Result<Self,ConversionError>{
                exact!(Self::mean_round(xs,Rounding::HalfEven))
            }
            /// One pass over exponents that are close together. None if the
            /// exact sum needs more than L limbs.
            const fn mean_near<const L: usize>(xs:&[Self],mode:Rounding)->Option<Rounded<Self>>{
                let mut sum=Total::<L>::ZERO;
                let (mut low,mut signs)=(i64::MAX,0);
                let mut rest=xs;
                while let [x,tail @ ..]=rest {
                    rest=tail;
                    let Some(x)=x.finite_value() else {return Some(Err(ConversionError::NonFinite))};
                    if x.e<low {low=x.e;}
                    signs |= if x.neg {2}else{1};
                    if !sum.add(&x) {return None;}
                }
                let (m,neg)=sum.finish();
                let v=if is_zero(&m) {
                    let neg=signs==2 || (signs==3 && matches!(mode,Rounding::Floor));
                    Value::new(neg,Wide::ZERO,low)
                } else {
                    ratio(&m,&[xs.len() as u64],sum.exponent(),neg,low)
                };
                Some(Self::finish_reduction(v,mode))
            }
            /// Divide the unrounded sum by the count and round once.
            ///
            /// # Errors
            ///
            /// Rejects empty or nonfinite samples.
            pub const fn mean_round(xs:&[Self],mode:Rounding)->Rounded<Self>{
                if xs.is_empty(){return Err(ConversionError::Invalid);}
                let z=if size_of::<Self>()<=20 {
                    Self::mean_near::<8>(xs,mode)
                } else {
                    Self::mean_near::<16>(xs,mode)
                };
                match z {
                    Some(z)=>z,
                    None=>Self::mean_far(xs,mode),
                }
            }
            /// Replay the inputs in windows, whatever their exponents.
            const fn mean_far(xs:&[Self],mode:Rounding)->Rounded<Self>{
                let mut low=i64::MAX;
                let mut signs=0;
                let mut rest=xs;
                while let [x,tail @ ..]=rest {
                    let Some(v)=x.finite_value() else {return Err(ConversionError::NonFinite)};
                    if v.e<low {low=v.e;}
                    signs |= if v.neg {2} else {1};
                    rest=tail;
                }
                let mut bins=Bins::new(low);
                loop {
                    let mut rest=xs;
                    while let [x,tail @ ..]=rest {
                        if let Some(v)=x.finite_value(){bins.add(v);}
                        rest=tail;
                    }
                    if !bins.advance(){break;}
                }
                let (head,neg)=bins.finish(signs,mode);
                Self::finish_reduction(head.divide(xs.len() as u64).value(neg,low),mode)
            }
        }
        forward!($t$(<$($s),+>)? $(where $prec)?);
    };
    (@finish ieee,$v:ident,$mode:ident)=>{ Ok(Self::reduction_round($v,$mode)) };
    (@finish $kind:ident,$v:ident,$mode:ident)=>{{
        match Self::fit($v,Some($mode)) {
            Ok(x)=>{
                let Some(y)=x.finite_value() else {return Err(ConversionError::Range)};
                let shift=y.e-$v.e;
                let flags=if $v.tail || (shift>0 && $v.cut(shift).1) {
                    Status(Status::ROUNDED.0|Status::INEXACT.0)
                } else if shift>0 && !$v.exact_zero(){Status::ROUNDED}else{Status::EMPTY};
                Ok((x,flags))
            }
            Err(e)=>Err(e),
        }
    }};
}

/// Convert a once-rounded result to the exact-only API.
macro_rules! exact {
    ($z:expr) => {
        match $z {
            Ok((_, s)) if s.contains(Status::OVERFLOW) => Err(ConversionError::Range),
            Ok((_, s)) if s.contains(Status::INEXACT) => Err(ConversionError::Inexact),
            Ok((x, _)) => Ok(x),
            Err(e) => Err(e),
        }
    };
}
formats!(bounded);
#[cfg(feature = "alloc")]
forward!(Decimal);

impl InterchangeContext {
    /// Record the conditions of a single mean operation.
    ///
    /// # Errors
    ///
    /// Rejects empty or nonfinite samples.
    pub fn mean<T: crate::DecimalInterchange + DecimalMean>(
        &mut self,
        xs: &[T],
    ) -> Result<T, ConversionError> {
        Ok(self.record(T::try_mean_round(xs, self.rounding)?))
    }
}

mod total;
mod weighted;
pub use weighted::DecimalWeightedMean;

mod norms;
pub use norms::DecimalNorm;
pub(crate) use norms::length;

mod quadrature;
pub use quadrature::{DecimalQuadrature, Quadrature};

mod interpolate;
pub use interpolate::{DecimalInterpolate, LinearTable};

mod moments;
pub use moments::{
    DecimalMoments, ExactCovariance, ExactVariance, Population, SparseDot, SparseSum,
};
