//! Exact finite decomposition, independent of the arithmetic context.

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
    bounded::{Value, Wide, digits, div_small, scale_256},
    traits::inspect::zeros,
};
#[cfg(feature = "alloc")]
use crate::{BigInt, BigUint, Decimal, Small};

/// Exact components of finite decimal numbers. Neither the split nor
/// reduction rounds the input to a working precision.
///
/// ```
/// use decimal::{DecimalDecompose, d64};
/// let x = "-12.30".parse::<d64>()?;
/// let (i, f) = x.try_split()?;
/// assert_eq!(i, "-12".parse::<d64>()?);
/// assert_eq!(f, "-0.30".parse::<d64>()?);
/// assert_eq!(x.significand()?, "-1.230".parse::<d64>()?);
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub trait DecimalDecompose: Sized {
    /// Bounded inputs use two signed scale-zero 256-bit integers.
    /// Arbitrary precision uses a signed numerator and unsigned denominator.
    type Ratio;
    /// Split toward zero. Both components retain the sign and quantum where supported.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs.
    fn try_split(&self) -> Result<(Self, Self), ConversionError>;
    /// Signed fractional part, including signed zero.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs.
    fn try_fract(&self) -> Result<Self, ConversionError>;
    /// Strip trailing zeros as far as the format permits. Zero prefers exponent zero.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs.
    fn try_reduce(&self) -> Result<Self, ConversionError>;
    /// Signed coefficient scaled to magnitude in [1, 10), or signed zero.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs and results that cannot fit the destination exactly.
    fn try_significand(&self) -> Result<Self, ConversionError>;
    /// Reduced numerator and positive denominator.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs and results exceeding the output or expansion limits.
    fn try_to_ratio(&self) -> Result<Self::Ratio, ConversionError>;
}

/// Retain the original exponent for both outputs. Never expand an implied zero run.
const fn split(v: Value) -> (Value, Value) {
    let whole = if v.e >= 0 {
        v.m
    } else if v.adjusted() < 0 {
        Wide::ZERO
    } else {
        scale_256(v.cut(-v.e).0, (-v.e) as u32)
    };
    (
        Value { m: whole, ..v },
        Value {
            m: v.m.wrapping_sub(whole),
            ..v
        },
    )
}

/// Cancel twos and fives before forming the denominator. Each surviving
/// factor multiplies a number of at most 255 bits, so the product fits.
const fn ratio(v: Value) -> Result<(Fixed256<0>, Fixed256<0>), ConversionError> {
    let mut m = v.m;
    let mut d = Wide::ONE;
    if v.exact_zero() {
        return Ok((Fixed256::ZERO, Fixed256::from_i128(1)));
    }
    if v.e >= 0 {
        if v.adjusted() >= 77 {
            return Err(ConversionError::Range);
        }
        m = scale_256(m, v.e as u32);
    } else {
        // 10^scale divides the product of the original magnitude and
        // reduced denominator, both at most 2^255.
        if v.e < -153 {
            return Err(ConversionError::Range);
        }
        let scale = (-v.e) as u32;
        if scale <= 38 && m.bit_len() <= 128 {
            let (n, den) = crate::rational::decimal_ratio(crate::traits::integer::short(m), scale);
            m = crate::traits::integer::extend(n);
            d = crate::traits::integer::extend(den);
        } else {
            let z = m.trailing_zeros();
            let twos = if z < scale as usize {
                z
            } else {
                scale as usize
            };
            m = m.wrapping_shr(twos);
            d = d.wrapping_shl(scale as usize - twos);
            let mut fives = scale;
            while fives > 0 {
                let (q, r) = div_small(m, 5);
                if r != 0 {
                    break;
                }
                m = q;
                fives -= 1;
            }
            // 5^27 fits a limb. Each step starts with at most 255 bits.
            while fives > 0 {
                let step = if fives > 27 { 27 } else { fives };
                d = crate::bounded::mul_digit(d, 5u64.pow(step));
                if d.bit_len() > 255 {
                    return Err(ConversionError::Range);
                }
                fives -= step;
            }
        }
    }
    let n = match Fixed256::fit(Value::new(v.neg, m, 0), None) {
        Ok(n) => n,
        Err(e) => return Err(e),
    };
    match Fixed256::fit(Value::new(false, d, 0), None) {
        Ok(d) => Ok((n, d)),
        Err(e) => Err(e),
    }
}

/// Forward the fallible API for generic callers.
macro_rules! forward {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $ratio:ty) => {
        impl$(<$(const $s:i16),+>)? DecimalDecompose for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            type Ratio = $ratio;
            fn try_split(&self) -> Result<(Self,Self),ConversionError> { self.split() }
            fn try_fract(&self) -> Result<Self,ConversionError> { self.fract() }
            fn try_reduce(&self) -> Result<Self,ConversionError> { self.reduce() }
            fn try_significand(&self) -> Result<Self,ConversionError> { self.significand() }
            fn try_to_ratio(&self) -> Result<Self::Ratio,ConversionError> { self.to_ratio() }
        }
    };
}

/// Apply a macro to the finite formats with their stored exponent limits.
macro_rules! formats {
    ($apply:ident) => {
        $apply!(Bid32, ieee);
        $apply!(Bid64, ieee);
        $apply!(Bid96, ieee);
        $apply!(Bid128, ieee);
        $apply!(Bid256, ieee);
        $apply!(Dpd32, ieee);
        $apply!(Dpd64, ieee);
        $apply!(Dpd96, ieee);
        $apply!(Dpd128, ieee);
        $apply!(Dpd256, ieee);
        $apply!(Fixed32<S>, fixed);
        $apply!(Fixed64<S>, fixed);
        $apply!(Fixed96<S>, fixed);
        $apply!(Fixed128<S>, fixed);
        $apply!(Fixed256<S>, fixed);
        $apply!(Numeric<P,S> where P, fixed);
        $apply!(Compact64, scaled);
        $apply!(Scaled96, scaled);
        $apply!(Scaled128, scaled);
        $apply!(Scaled256, scaled);
        $apply!(DotNetDecimal, dotnet);
    };
}

/// Share the finite conversion and the storage bounds across both components.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Largest supported storage exponent.
            pub(crate) const TOP_EXP: i64 = bounded!(@top $kind $(, $($s),+)?);
            /// Require an exact finite result without context rounding.
            pub(crate) const fn from_value(v:Value) -> Result<Self,ConversionError> {
                bounded!(@out $kind, v)
            }
            /// Split toward zero, preserving the input quantum.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs.
            pub const fn split(&self) -> Result<(Self,Self),ConversionError> {
                let Some(v) = self.finite_value() else { return Err(ConversionError::NonFinite) };
                let (a,b) = split(v);
                match (Self::from_value(a),Self::from_value(b)) {
                    (Ok(i),Ok(f)) => Ok((i,f)),
                    (Err(e),_)|(_,Err(e)) => Err(e),
                }
            }
            /// Signed fractional part, including signed zero where supported.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs.
            pub const fn fract(&self) -> Result<Self,ConversionError> {
                let Some(v) = self.finite_value() else { return Err(ConversionError::NonFinite) };
                Self::from_value(split(v).1)
            }
            /// Remove trailing zeros within the storage exponent limits.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs.
            pub const fn reduce(&self) -> Result<Self,ConversionError> {
                let Some(v) = self.finite_value() else { return Err(ConversionError::NonFinite) };
                if v.exact_zero() { return Self::from_value(Value { e:0, ..v }); }
                let n = zeros(v.m) as i64;
                let shift = if v.e+n > Self::TOP_EXP { Self::TOP_EXP-v.e } else { n };
                Self::from_value(Value::new(v.neg, v.cut(shift).0, v.e+shift))
            }
            /// Return the signed significand with one leading digit, or signed zero.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs and unrepresentable normalized fractions.
            pub const fn significand(&self) -> Result<Self,ConversionError> {
                let Some(v) = self.finite_value() else { return Err(ConversionError::NonFinite) };
                Self::from_value(Value { e:1-digits(v.m), ..v })
            }
            /// Convert exactly, discarding the quantum and sign of zero.
            ///
            /// # Errors
            ///
            /// Uses the same finite expansion limits as to_ratio.
            pub const fn to_rational(&self)->Result<crate::Rational256,ConversionError>{
                match self.to_ratio(){
                    Ok((n,d))=>Ok(crate::Rational256::from_reduced_decimal(n,d)),
                    Err(e)=>Err(e)
                }
            }

            /// Divide once at the destination precision with explicit rounding.
            ///
            /// # Errors
            ///
            /// Rejects fixed-point overflow.
            pub const fn from_rational_round(x:crate::Rational256,mode:crate::Rounding)->Result<(Self,crate::Status),ConversionError>{
                Self::finish_reduction(x.quotient(bounded!(@places $kind $(, $($s),+)?),bounded!(@digits $kind,$t)),mode)
            }

            /// Require an exactly representable rational value.
            ///
            /// # Errors
            ///
            /// Rejects inexact conversion and overflow.
            pub const fn from_rational_exact(x:crate::Rational256)->Result<Self,ConversionError>{
                match Self::from_rational_round(x,crate::Rounding::HalfEven){
                    Ok((_,s)) if s.contains(crate::Status::OVERFLOW)=>Err(ConversionError::Range),
                    Ok((_,s)) if s.contains(crate::Status::INEXACT)=>Err(ConversionError::Inexact),
                    Ok((y,_))=>Ok(y),
                    Err(e)=>Err(e)
                }
            }
            #[cfg(feature = "alloc")]
            /// Round an arbitrary-precision fraction once to this format.
            /// Returns destination flags, including IEEE overflow and underflow.
            /// For bounded fractions use [`Self::from_rational_round`].
            ///
            /// # Errors
            ///
            /// Rejects fixed-point overflow and unsupported intermediate ranges.
            pub fn from_big_rational_round(x:&crate::Rational,mode:crate::Rounding)->Result<(Self,crate::Status),ConversionError>{
                Self::finish_reduction(x.bounded_quotient()?, mode)
            }

            #[cfg(feature = "alloc")]
            /// Convert an arbitrary-precision fraction without changing its value.
            ///
            /// # Errors
            ///
            /// Rejects overflow and results that require rounding nonzero digits.
            pub fn from_big_rational_exact(x:&crate::Rational)->Result<Self,ConversionError>{
                let (y, flags) = Self::from_big_rational_round(x,crate::Rounding::HalfEven)?;
                if flags.contains(crate::Status::OVERFLOW) {
                    Err(ConversionError::Range)
                } else if flags.contains(crate::Status::INEXACT) {
                    Err(ConversionError::Inexact)
                } else {
                    Ok(y)
                }
            }

            /// Reduced numerator and positive denominator in signed 256-bit integers.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs and ratios exceeding either signed integer.
            pub const fn to_ratio(&self) -> Result<(Fixed256<0>,Fixed256<0>),ConversionError> {
                let Some(v) = self.finite_value() else { return Err(ConversionError::NonFinite) };
                ratio(v)
            }
        }
        forward!($t$(<$($s),+>)? $(where $prec)?, (Fixed256<0>,Fixed256<0>));
    };
    (@top fixed,$p:ident,$s:ident) => { -($s as i64) };
    (@top fixed,$s:ident) => { -($s as i64) };
    (@top scaled) => { -(Self::MIN_SCALE as i64) };
    (@top ieee) => { Self::EMAX - Self::DIGITS as i64 + 1 };
    (@top dotnet) => { 0 };
    // Division stops one place past the scale, or one digit past the
    // coefficient, whichever comes first.
    (@places fixed,$p:ident,$s:ident) => { $s as i64 + 1 };
    (@places fixed,$s:ident) => { $s as i64 + 1 };
    (@places $kind:ident) => { i64::MAX };
    (@digits ieee,$t:ident) => { Self::DIGITS as i64 + 1 };
    (@digits $kind:ident,Fixed256) => { 78 };
    (@digits $kind:ident,Scaled256) => { 78 };
    (@digits $kind:ident,Numeric) => { 78 };
    (@digits $kind:ident,$t:ident) => { 40 };
    (@out ieee, $v:ident) => { Self::exact_finite($v) };
    (@out $kind:ident, $v:ident) => { Self::fit($v,None) };
}
formats!(bounded);
pub(crate) use formats;

#[cfg(feature = "alloc")]
forward!(Decimal, (BigInt, BigUint));

#[cfg(feature = "alloc")]
impl Decimal {
    /// Split toward zero, retaining the sign and exponent on both outputs.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs.
    pub fn split(&self) -> Result<(Self, Self), ConversionError> {
        if !self.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        let zero = Self::raw(self.neg, Small(0), self.exp);
        if self.exp >= 0 || self.is_zero() {
            return Ok((self.clone(), zero));
        }
        if self.adjusted() < 0 {
            return Ok((zero, self.clone()));
        }
        let r = self.coeff.low((-self.exp) as usize);
        Ok((
            Self::raw(self.neg, self.coeff.sub(&r), self.exp),
            Self::raw(self.neg, r, self.exp),
        ))
    }

    /// Signed fractional part with the source exponent.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs.
    pub fn fract(&self) -> Result<Self, ConversionError> {
        Ok(self.split()?.1)
    }

    /// Exact reduction independent of the current context.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs.
    pub fn reduce(&self) -> Result<Self, ConversionError> {
        if !self.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        let mut v = self.clone();
        if v.is_zero() {
            v.exp = 0;
        } else {
            let room = (crate::MAX_EXPONENT + crate::MAX_PRECISION as i64 - v.exp).max(0);
            v.exp += v.coeff.strip(usize::try_from(room).unwrap_or(usize::MAX)) as i64;
        }
        Ok(v)
    }

    /// Exact signed significand with magnitude in [1, 10), or signed zero.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs.
    pub fn significand(&self) -> Result<Self, ConversionError> {
        if !self.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        Ok(Self::raw(
            self.neg,
            self.coeff.clone(),
            1 - self.precision() as i64,
        ))
    }
}
