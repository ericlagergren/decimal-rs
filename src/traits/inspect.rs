//! Decimal digit queries. Positions count powers of ten from the units digit.

#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::iter::FusedIterator;

#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128,
    Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96, Scaled128, Scaled256,
    bounded::{Value, Wide, digits, div_small, last_digit},
};

/// Stored coefficient digits in display order, without a sign, radix point or
/// implicit zeros from the exponent. A zero coefficient has one digit.
#[derive(Debug, Clone)]
pub struct Digits {
    /// Filled in reverse order so leading zero padding never escapes.
    buf: [u8; 77],
    /// Exclusive upper index.
    end: usize,
    /// Inclusive lower index.
    start: usize,
}

impl Digits {
    /// Extract blocks of 19 digits from a magnitude at most 2^255.
    #[expect(
        clippy::indexing_slicing,
        reason = "the signed magnitude has at most 77 decimal digits"
    )]
    const fn new(v: Option<Value>) -> Self {
        let mut out = Self {
            buf: [0; 77],
            end: 0,
            start: 0,
        };
        if let Some(v) = v {
            let mut m = v.m;
            let len = digits(m) as usize;
            while out.end < len {
                let (q, mut r) = div_small(m, 10_000_000_000_000_000_000);
                m = q;
                let stop = out.end + 19;
                while out.end < stop && out.end < len {
                    out.buf[out.end] = (r % 10) as u8;
                    out.end += 1;
                    r /= 10;
                }
            }
        }
        out
    }
}

impl Iterator for Digits {
    type Item = u8;
    fn next(&mut self) -> Option<u8> {
        if self.end == self.start {
            return None;
        }
        self.end -= 1;
        self.buf.get(self.end).copied()
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let n = self.end - self.start;
        (n, Some(n))
    }
}
impl DoubleEndedIterator for Digits {
    fn next_back(&mut self) -> Option<u8> {
        if self.end == self.start {
            return None;
        }
        self.start += 1;
        self.buf.get(self.start - 1).copied()
    }
}
impl ExactSizeIterator for Digits {}
impl FusedIterator for Digits {}

/// Inspect the stored quantum separately from the numerical value.
/// Nonfinite values give empty iterators, zero counts, false predicates
/// and no digit. NaN payloads are never interpreted as coefficients.
///
/// ```
/// use decimal::d64;
/// let x = "0.01200".parse::<d64>()?;
/// assert_eq!(x.digits().collect::<Vec<_>>(), [1, 2, 0, 0]);
/// assert_eq!(x.fractional_digits(), 5);
/// assert_eq!(x.significant_digits(), 2);
/// assert_eq!(x.digit_at(-3), Some(2));
/// assert!(x.fits_precision_scale(2, 3));
/// # Ok::<(), decimal::ParseError>(())
/// ```
pub trait DecimalInspect {
    /// Digits from most to least significant.
    type DigitIter: DoubleEndedIterator<Item = u8> + ExactSizeIterator + FusedIterator;
    /// Iterate the coefficient including stored trailing zeros.
    fn digits(&self) -> Self::DigitIter;
    /// Stored coefficient length, counting zero as one digit.
    fn coefficient_digits(&self) -> usize;
    /// Digits before the radix point, counting the zero in 0.1.
    fn integer_digits(&self) -> u64;
    /// Fractional places implied by the stored exponent.
    fn fractional_digits(&self) -> u64;
    /// Coefficient length after removing trailing zeros, one for zero.
    fn significant_digits(&self) -> usize;
    /// Number of removable decimal zeros in a nonzero coefficient.
    fn trailing_zeros(&self) -> usize;
    /// Digit at 10^position, zero outside a finite coefficient.
    fn digit_at(&self, position: i64) -> Option<u8>;
    /// Whether the value is ten raised to an integer power.
    fn is_power_of_ten(&self) -> bool;
    /// Whether the value is an even integer.
    fn is_even(&self) -> bool;
    /// Whether the value is an odd integer.
    fn is_odd(&self) -> bool;
    /// Whether multiplying by 10^scale gives an integer of at most p digits.
    fn fits_precision_scale(&self, p: usize, scale: i64) -> bool;
}

/// Count removable zeros in blocks, including runs crossing limb boundaries.
pub(crate) const fn zeros(mut m: Wide) -> usize {
    let mut n = 0;
    while m.bit_len() != 0 {
        let (q, mut r) = div_small(m, 10_000_000_000_000_000_000);
        if r != 0 {
            while r % 10 == 0 {
                n += 1;
                r /= 10;
            }
            break;
        }
        n += 19;
        m = q;
    }
    n
}

/// Compare in i128 so even an extreme requested scale is well defined.
const fn fits(p: usize, scale: i64, e: i64, len: usize, trailing: usize) -> bool {
    let shift = scale as i128 + e as i128;
    shift >= -(trailing as i128) && len as i128 + shift <= p as i128
}

/// Generate the common queries once for bounded and arbitrary precision.
macro_rules! inspect {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $iter:ty, [$($c:tt)?]) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Integer places, including a single zero for magnitudes below one.
            pub $($c)? fn integer_digits(&self) -> u64 {
                let len = self.coefficient_digits();
                if len == 0 { return 0; }
                let n = self.inspect_exp() + len as i64;
                if n < 1 || self.inspect_zero() { 1 } else { n as u64 }
            }
            /// Number of stored fractional places, including trailing zeros.
            pub const fn fractional_digits(&self) -> u64 {
                let e = self.inspect_exp();
                if e < 0 { e.unsigned_abs() } else { 0 }
            }
            /// Coefficient length ignoring trailing zeros, one for zero.
            pub $($c)? fn significant_digits(&self) -> usize {
                self.coefficient_digits() - self.trailing_zeros()
            }
            /// Whether this is an even integer, including either zero.
            pub $($c)? fn is_even(&self) -> bool { matches!(self.parity(), Some(false)) }
            /// Whether this is an odd integer.
            pub $($c)? fn is_odd(&self) -> bool { matches!(self.parity(), Some(true)) }
            /// Exact fit in a decimal column with positive precision and signed scale.
            pub $($c)? fn fits_precision_scale(&self, p: usize, scale: i64) -> bool {
                if p == 0 { return false; }
                if self.inspect_zero() { return true; }
                let len = self.coefficient_digits();
                let e = self.inspect_exp();
                len != 0 && fits(p, scale, e, len, if e as i128 + (scale as i128) < 0 {
                    self.trailing_zeros()
                } else { 0 })
            }
        }
        impl$(<$(const $s:i16),+>)? DecimalInspect for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            type DigitIter = $iter;
            fn digits(&self) -> Self::DigitIter { Self::digits(self) }
            fn coefficient_digits(&self) -> usize { Self::coefficient_digits(self) }
            fn integer_digits(&self) -> u64 { Self::integer_digits(self) }
            fn fractional_digits(&self) -> u64 { Self::fractional_digits(self) }
            fn significant_digits(&self) -> usize { Self::significant_digits(self) }
            fn trailing_zeros(&self) -> usize { Self::trailing_zeros(self) }
            fn digit_at(&self, position: i64) -> Option<u8> { Self::digit_at(self, position) }
            fn is_power_of_ten(&self) -> bool { Self::is_power_of_ten(self) }
            fn is_even(&self) -> bool { Self::is_even(self) }
            fn is_odd(&self) -> bool { Self::is_odd(self) }
            fn fits_precision_scale(&self,p:usize,scale:i64) -> bool { Self::fits_precision_scale(self,p,scale) }
        }
    };
}

/// Use one common finite view for all concrete representations.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Exponent of the leading digit, including the stored exponent of zero.
            pub const fn adjusted(&self) -> i64 {
                self.exponent() + self.precision() as i64 - 1
            }
            /// Equal finite exponents, two infinities or two NaNs.
            pub const fn same_quantum(&self, other: &Self) -> bool {
                if self.is_finite() {
                    other.is_finite() && self.exponent() == other.exponent()
                } else {
                    (self.is_nan() && other.is_nan()) || (self.is_infinite() && other.is_infinite())
                }
            }
            /// Exact unpacking without a context or allocation.
            pub(crate) const fn finite_value(self) -> Option<Value> {
                bounded!(@get $kind, self)
            }
            /// Stored exponent, zero for specials.
            const fn inspect_exp(&self) -> i64 {
                match self.finite_value() { Some(v) => v.e, None => 0 }
            }
            /// Either sign of finite zero.
            pub(crate) const fn inspect_zero(&self) -> bool {
                matches!(self.finite_value(), Some(v) if v.exact_zero())
            }
            /// Iterate the stored coefficient, most significant digit first.
            pub const fn digits(&self) -> Digits { Digits::new(self.finite_value()) }
            /// Stored coefficient length including trailing zeros.
            pub const fn coefficient_digits(&self) -> usize {
                match self.finite_value() { Some(v) => digits(v.m) as usize, None => 0 }
            }
            /// Removable decimal zeros, zero for zero and specials.
            pub const fn trailing_zeros(&self) -> usize {
                match self.finite_value() { Some(v) => zeros(v.m), None => 0 }
            }
            /// Digit at 10^position, or None for nonfinite inputs.
            pub const fn digit_at(&self, position:i64) -> Option<u8> {
                let Some(v) = self.finite_value() else { return None };
                if position < v.e || position > v.adjusted() { return Some(0); }
                Some(last_digit(v.cut(position-v.e).0))
            }
            /// True for 10^k for any integer k.
            pub const fn is_power_of_ten(&self) -> bool {
                let Some(v) = self.finite_value() else { return false };
                if v.neg { return false; }
                let (q,lost,_) = v.cut(digits(v.m)-1);
                !lost && q.bit_len() == 1
            }
            /// Parity is undefined if any nonzero fractional digit remains.
            const fn parity(&self) -> Option<bool> {
                let Some(v) = self.finite_value() else { return None };
                if v.e > 0 { return Some(false); }
                let (q,lost,_) = v.cut(-v.e);
                if lost { None } else { Some(q.bit(0)) }
            }
        }
        inspect!($t$(<$($s),+>)? $(where $prec)?, Digits, [const]);
    };
    (@get ieee,$x:ident) => { if $x.is_finite() { Some($x.fields().wide()) } else { None } };
    (@get wide,$x:ident) => { Some($x.fields()) };
    // Generic types compile in the caller's crate, which would call wide.
    (@get compact,$x:ident) => {{
        let d = $x.fields();
        let m = [d.coeff as u64, (d.coeff >> 64) as u64, 0, 0, 0, 0, 0, 0];
        Some(Value::new(d.neg, Wide::from_limbs(m), d.exp))
    }};
}
bounded!(Bid32, ieee);
bounded!(Bid64, ieee);
bounded!(Bid96, ieee);
bounded!(Bid128, ieee);
bounded!(Bid256, ieee);
bounded!(Dpd32, ieee);
bounded!(Dpd64, ieee);
bounded!(Dpd96, ieee);
bounded!(Dpd128, ieee);
bounded!(Dpd256, ieee);
bounded!(Fixed32<S>, compact);
bounded!(Fixed64<S>, compact);
bounded!(Fixed96<S>, compact);
bounded!(Fixed128<S>, compact);
bounded!(Fixed256<S>, wide);
bounded!(Numeric<P,S> where P, wide);
bounded!(Compact64, compact);
bounded!(Scaled96, compact);
bounded!(Scaled128, compact);
bounded!(Scaled256, wide);
bounded!(DotNetDecimal, compact);

#[cfg(feature = "alloc")]
inspect!(Decimal, alloc::vec::IntoIter<u8>, [const]);

#[cfg(feature = "alloc")]
impl Decimal {
    /// Stored exponent for the common queries.
    const fn inspect_exp(&self) -> i64 {
        self.exp
    }
    /// Handle signed zero before scaling.
    const fn inspect_zero(&self) -> bool {
        self.is_zero()
    }
    /// Iterate the coefficient from the leading digit.
    pub fn digits(&self) -> alloc::vec::IntoIter<u8> {
        if self.is_finite() {
            self.coeff.decimal_digits().into_iter()
        } else {
            Vec::new().into_iter()
        }
    }
    /// Stored coefficient length including trailing zeros.
    pub const fn coefficient_digits(&self) -> usize {
        if self.is_finite() {
            self.precision()
        } else {
            0
        }
    }
    /// Count removable trailing zeros, zero for zero or specials.
    pub const fn trailing_zeros(&self) -> usize {
        if self.is_finite() {
            self.coeff.trailing()
        } else {
            0
        }
    }
    /// Digit at 10^position, or None for nonfinite inputs.
    pub const fn digit_at(&self, position: i64) -> Option<u8> {
        if !self.is_finite() {
            return None;
        }
        if position < self.exp || position > self.adjusted() {
            return Some(0);
        }
        Some(self.coeff.digit((position - self.exp) as usize))
    }
    /// True for 10^k for any integer k.
    pub const fn is_power_of_ten(&self) -> bool {
        if !self.is_finite() || self.neg {
            return false;
        }
        let zeros = self.trailing_zeros();
        self.precision() == zeros + 1 && self.coeff.digit(zeros) == 1
    }
    /// Extract parity from an exact integer only.
    const fn parity(&self) -> Option<bool> {
        if !self.is_finite() {
            return None;
        }
        if self.exp > 0 {
            return Some(false);
        }
        if self.exp == 0 {
            return Some(self.coeff.odd());
        }
        if self.is_zero() {
            return Some(false);
        }
        let cut = self.exp.unsigned_abs();
        if cut > self.trailing_zeros() as u64 {
            None
        } else {
            Some(self.coeff.digit(cut as usize) & 1 == 1)
        }
    }
}
