//! Quotients of two exact sums, including signed-weight cancellation.

use core::cmp::Ordering;

use super::{
    Bins, Rounded,
    bins::trim,
    total::{Total, ratio},
};
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, InterchangeContext,
    Numeric, Rounding, Scaled96, Scaled128, Scaled256, Status,
    bounded::{Value, Wide, digits, div_small, product_256, scale_256},
    limbs::{self, is_zero},
    traits::{
        decompose::formats,
        integer::{divide, extend},
    },
};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal};

/// Sum of value-weight products divided by the sum of the weights.
/// Signed weights are supported. Zero weights are ignored after validation.
/// No intermediate product, sum or normalized weight is rounded.
///
/// ```
/// use decimal::Fixed64;
/// type F = Fixed64<0>;
/// let x = [F::from_raw(10), F::from_raw(30)];
/// let w = [F::from_raw(3), F::from_raw(1)];
/// assert_eq!(F::weighted_mean_exact(&x,&w)?.raw(),15);
/// # Ok::<(),decimal::ConversionError>(())
/// ```
pub trait DecimalWeightedMean: Sized {
    /// Weighted mean, with ties to even.
    ///
    /// # Errors
    ///
    /// Rejects empty or mismatched samples, nonfinite inputs, zero total
    /// weight, excessive expansion and fixed-point overflow.
    fn try_weighted_mean(xs: &[Self], weights: &[Self]) -> Result<Self, ConversionError>;
    /// Weighted mean with explicit rounding and final flags.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [Self::try_weighted_mean].
    fn try_weighted_mean_round(xs: &[Self], weights: &[Self], mode: Rounding) -> Rounded<Self>;
    /// Weighted mean requiring exact representation.
    ///
    /// # Errors
    ///
    /// Also rejects nonterminating or unrepresentable results.
    fn try_weighted_mean_exact(xs: &[Self], weights: &[Self]) -> Result<Self, ConversionError>;
}

/// Lower estimate with at least 80 digits unless division terminates early. Each
/// truncated operand has at least 91 digits, so even two one-unit
/// prefix errors change the scaled quotient by less than one. If either
/// tail is present, compare against the original terms to settle the last
/// digit and sticky bit. A zero denominator has already been rejected.
const fn estimate(a: Value, b: Value, preferred: i64) -> Value {
    let mut n = a.m;
    let mut d = if b.tail {
        b.m.wrapping_add(Wide::ONE)
    } else {
        b.m
    };
    let shift = digits(b.m) - digits(a.m);
    if shift > 0 {
        n = scale_256(n, shift as u32);
    }
    if shift < 0 {
        d = scale_256(d, (-shift) as u32);
    }
    let (mut q, mut r) = divide(n, d);
    let mut left = 80;
    while left > 0 && (r.bit_len() != 0 || a.tail || b.tail) {
        let k = if left > 14 { 14 } else { left };
        let (block, rem) = divide(scale_256(r, k), d);
        q = scale_256(q, k).wrapping_add(block);
        r = rem;
        left -= k;
    }
    // Normalizing the divisor may have removed significant trailing
    // zeros from a terminating result. Restore the preferred exponent
    // up to the guard budget, letting the destination report any cut.
    let mut e = a.e - b.e - shift - (80 - left) as i64;
    if left > 0 && e > preferred {
        let pad = if e - preferred > left as i64 {
            left
        } else {
            (e - preferred) as u32
        };
        q = scale_256(q, pad);
        e -= pad as i64;
    }
    Value {
        m: q,
        e,
        neg: a.neg ^ b.neg,
        tail: r.bit_len() != 0,
    }
}

/// Accumulate x*w - candidate*w. Split the 81-digit candidate so each
/// multiplier fits four limbs and each product uses the existing kernel.
const fn residual(bins: &mut Bins, x: Value, w: Value, q: Value) {
    bins.add(product(x, w));
    let (hi, lo) = div_small(q.m, 1_000_000_000);
    let neg = !(q.neg ^ w.neg);
    bins.add(Value::new(neg, product_256(hi, w.m), q.e + w.e + 9));
    bins.add(Value::new(
        neg,
        product_256(extend(lo as u128), w.m),
        q.e + w.e,
    ));
}

/// Exact product of two bounded terms.
#[inline]
const fn product(x: Value, y: Value) -> Value {
    let (neg, e) = (x.neg ^ y.neg, x.e + y.e);
    if let ([a, b, 0, 0, ..], [c, d, 0, 0, ..]) = (x.m.into_limbs(), y.m.into_limbs()) {
        let ([a, b], [c, d]) = limbs::mul([a, b], [c, d]);
        return Value::new(neg, Wide::from_limbs([a, b, c, d, 0, 0, 0, 0]), e);
    }
    Value::new(neg, product_256(x.m, y.m), e)
}

/// Select which sum to replay.
#[derive(Clone, Copy)]
enum Sum {
    /// Total signed weight.
    Weight,
    /// Sum of complete products.
    Dot,
    /// Difference against a proposed quotient.
    Residual(Value),
}

/// Generic dispatch to the concrete implementation.
macro_rules! forward {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?) => {
        impl$(<$(const $s:i16),+>)? DecimalWeightedMean for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_weighted_mean(xs:&[Self],w:&[Self])->Result<Self,ConversionError>{Self::weighted_mean(xs,w)}
            fn try_weighted_mean_round(xs:&[Self],w:&[Self],mode:Rounding)->Rounded<Self>{Self::weighted_mean_round(xs,w,mode)}
            fn try_weighted_mean_exact(xs:&[Self],w:&[Self])->Result<Self,ConversionError>{Self::weighted_mean_exact(xs,w)}
        }
    };
}

/// Concrete const slice access with one shared arithmetic kernel.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Inputs were checked for length and finiteness before this pass.
            const fn weighted_sum<const ALTERNATE: bool>(xs:&[Self],weights:&[Self],what:Sum,low:i64,mode:Rounding)->Value{
                let mut bins=Bins::new(low);
                let mut signs=0;
                loop {
                    let (mut a,mut b)=(xs,weights);
                    while let ([x,xt @ ..],[w,wt @ ..])=(a,b) {
                        a=xt;
                        b=wt;
                        let (Some(x),Some(mut w))=(x.finite_value(),w.finite_value()) else {continue};
                        // Apply the alternating sign after decoding so even
                        // the most negative signed coefficient can be subtracted.
                        if ALTERNATE && (weights.len()-b.len())%2==0 { w.neg = !w.neg; }
                        if w.exact_zero(){continue;}
                        let term=match what {
                            Sum::Weight=>w,
                            Sum::Dot=>product(x,w),
                            Sum::Residual(q)=>{residual(&mut bins,x,w,q); continue;}
                        };
                        signs |= if term.neg {2}else{1};
                        bins.add(term);
                    }
                    if !bins.advance(){break;}
                }
                let (head,neg)=bins.finish(signs,mode);
                head.value(neg,low)
            }

            /// Compare the exact quotient magnitude with a candidate.
            const fn compare_weighted<const ALTERNATE: bool>(xs:&[Self],weights:&[Self],q:Value,n:Value,base:i64)->Ordering{
                let r=Self::weighted_sum::<ALTERNATE>(xs,weights,Sum::Residual(q),base,Rounding::Down);
                if r.exact_zero(){Ordering::Equal}
                else if r.neg==n.neg {Ordering::Greater} else {Ordering::Less}
            }

            /// Weighted mean with ties to even.
            ///
            /// # Errors
            ///
            /// Rejects empty or mismatched samples, nonfinite inputs, zero total weight and fixed-point overflow.
            pub const fn weighted_mean(xs:&[Self],weights:&[Self])->Result<Self,ConversionError>{
                match Self::weighted_mean_round(xs,weights,Rounding::HalfEven) {
                    Ok((v,_))=>Ok(v),Err(e)=>Err(e)
                }
            }
            /// Weighted mean without rounding.
            ///
            /// # Errors
            ///
            /// Also rejects nonterminating and unrepresentable quotients.
            pub const fn weighted_mean_exact(xs:&[Self],weights:&[Self])->Result<Self,ConversionError>{
                exact!(Self::weighted_mean_round(xs,weights,Rounding::HalfEven))
            }
            /// Weighted mean with explicit rounding and final flags.
            ///
            /// # Errors
            ///
            /// Rejects empty or mismatched samples, nonfinite inputs, zero total weight and fixed-point overflow.
            pub const fn weighted_mean_round(xs:&[Self],weights:&[Self],mode:Rounding)->Rounded<Self>{
                Self::signed_mean::<false>(xs, weights, mode)
            }

            /// One pass over exponents that are close together. None if the
            /// exact sums need more than L limbs.
            const fn near_mean<const ALTERNATE: bool,const L: usize>(
                xs: &[Self], weights: &[Self], mode: Rounding,
            ) -> Option<Rounded<Self>> {
                let (mut n,mut d)=(Total::<L>::ZERO,Total::<L>::ZERO);
                let (mut dot,mut low)=(i64::MAX,i64::MAX);
                let mut signs=0;
                let mut subtract=false;
                let (mut a,mut b)=(xs,weights);
                while let ([x,xt @ ..],[w,wt @ ..])=(a,b) {
                    a=xt;
                    b=wt;
                    let (Some(x),Some(mut w))=(x.finite_value(),w.finite_value()) else {
                        return Some(Err(ConversionError::NonFinite));
                    };
                    if ALTERNATE {
                        w.neg^=subtract;
                        subtract=!subtract;
                    }
                    if w.exact_zero(){continue;}
                    let term=product(x,w);
                    if w.e<low {low=w.e;}
                    if term.e<dot {dot=term.e;}
                    signs |= if term.neg {2}else{1};
                    if !d.add(&w) || !n.add(&term) {return None;}
                }
                if low==i64::MAX {return Some(Err(ConversionError::DivisionByZero));}
                let ((num,neg),(den,minus))=(n.finish(),d.finish());
                if is_zero(&den){return Some(Err(ConversionError::DivisionByZero));}
                if is_zero(&num){
                    let neg=signs==2 || (signs==3 && matches!(mode,Rounding::Floor));
                    let v=Value::new(neg^minus,Wide::ZERO,dot-low);
                    return Some(Self::finish_reduction(v,mode));
                }
                let v=ratio(&num,&den,n.exponent()-d.exponent(),neg^minus,dot-low);
                Some(Self::finish_reduction(v,mode))
            }

            /// Interpolation subtracts every other term in both sums.
            pub(super) const fn signed_mean<const ALTERNATE: bool>(
                xs: &[Self], weights: &[Self], mode: Rounding,
            ) -> Rounded<Self> {
                if xs.is_empty() || xs.len()!=weights.len(){return Err(ConversionError::Invalid);}
                let z=if size_of::<Self>()<=20 {
                    Self::near_mean::<ALTERNATE,8>(xs,weights,mode)
                } else {
                    Self::near_mean::<ALTERNATE,16>(xs,weights,mode)
                };
                match z {
                    Some(z)=>z,
                    None=>Self::far_mean::<ALTERNATE>(xs,weights,mode),
                }
            }

            /// Replay the inputs in windows, whatever their exponents.
            const fn far_mean<const ALTERNATE: bool>(
                xs: &[Self], weights: &[Self], mode: Rounding,
            ) -> Rounded<Self> {
                let (mut a,mut b)=(xs,weights);
                let (mut dot,mut low)=(i64::MAX,i64::MAX);
                while let ([x,xt @ ..],[w,wt @ ..])=(a,b) {
                    a=xt;
                    b=wt;
                    let (Some(x),Some(w))=(x.finite_value(),w.finite_value()) else {return Err(ConversionError::NonFinite)};
                    if w.exact_zero(){continue;}
                    if w.e<low {low=w.e;}
                    if x.e+w.e<dot {dot=x.e+w.e;}
                }
                if low==i64::MAX {return Err(ConversionError::DivisionByZero);}
                let d=Self::weighted_sum::<ALTERNATE>(xs,weights,Sum::Weight,low,mode);
                if d.exact_zero(){return Err(ConversionError::DivisionByZero);}
                let n=Self::weighted_sum::<ALTERNATE>(xs,weights,Sum::Dot,dot,mode);
                if n.exact_zero(){
                    return Self::finish_reduction(Value::new(n.neg^d.neg,Wide::ZERO,dot-low),mode);
                }
                let mut q=estimate(n,d,dot-low);
                if n.tail || d.tail {
                    let next=Value { m:q.m.wrapping_add(Wide::ONE),..q };
                    let low_bound=if dot<low+q.e {dot}else{low+q.e};
                    match Self::compare_weighted::<ALTERNATE>(xs,weights,next,n,low_bound){
                        Ordering::Less=>{
                            q.tail=!matches!(Self::compare_weighted::<ALTERNATE>(xs,weights,q,n,low_bound),Ordering::Equal);
                        }
                        side=>{q=next; q.tail=matches!(side,Ordering::Greater);}
                    }
                }
                Self::finish_reduction(trim(q,dot-low),mode)
            }
        }
        forward!($t$(<$($s),+>)? $(where $prec)?);
    };
}
formats!(bounded);

impl InterchangeContext {
    /// Record the conditions of the final weighted quotient.
    ///
    /// # Errors
    ///
    /// Propagates errors from [DecimalWeightedMean::try_weighted_mean].
    pub fn weighted_mean<T: crate::DecimalInterchange + DecimalWeightedMean>(
        &mut self,
        xs: &[T],
        weights: &[T],
    ) -> Result<T, ConversionError> {
        Ok(self.record(T::try_weighted_mean_round(xs, weights, self.rounding)?))
    }
}

#[cfg(feature = "alloc")]
forward!(Decimal);

#[cfg(feature = "alloc")]
impl Context {
    /// Divide the exact dot product by the exact signed weight sum.
    ///
    /// # Errors
    ///
    /// Rejects invalid samples, excessive expansion, a zero denominator
    /// and nonterminating division in an exact context.
    pub fn weighted_mean(
        &mut self,
        xs: &[Decimal],
        weights: &[Decimal],
    ) -> Result<Decimal, ConversionError> {
        use super::big::{Total, ratio};
        if xs.is_empty() || xs.len() != weights.len() {
            return Err(ConversionError::Invalid);
        }
        let (mut n, mut d) = (Total::new(), Total::new());
        for (x, w) in xs.iter().zip(weights) {
            if !x.is_finite() || !w.is_finite() {
                return Err(ConversionError::NonFinite);
            }
            if w.is_zero() {
                continue;
            }
            d.push(w)?;
            n.push(&Decimal::raw(
                x.neg ^ w.neg,
                x.coeff.mul(&w.coeff),
                x.exp + w.exp,
            ))?;
        }
        let divisor = d.finish(self.rounding);
        let sum = self.dividend(n, &divisor);
        ratio(self, sum, divisor)
    }
}

#[cfg(feature = "alloc")]
impl Decimal {
    /// Weighted mean at the default precision.
    ///
    /// # Errors
    ///
    /// Propagates invalid samples and division errors.
    pub fn weighted_mean(xs: &[Self], weights: &[Self]) -> Result<Self, ConversionError> {
        let mut cx = Context::DEFAULT;
        cx.weighted_mean(xs, weights)
    }
    /// Weighted mean at default precision with explicit rounding and final flags.
    ///
    /// # Errors
    ///
    /// Propagates invalid samples and division errors.
    pub fn weighted_mean_round(xs: &[Self], weights: &[Self], mode: Rounding) -> Rounded<Self> {
        let mut cx = Context::DEFAULT.with_rounding(mode);
        Ok((cx.weighted_mean(xs, weights)?, cx.status()))
    }
    /// Exact weighted mean.
    ///
    /// # Errors
    ///
    /// Also rejects nonterminating results.
    pub fn weighted_mean_exact(xs: &[Self], weights: &[Self]) -> Result<Self, ConversionError> {
        let mut cx = Context::UNLIMITED;
        cx.weighted_mean(xs, weights)
    }
}

#[cfg(test)]
mod tests {
    use std::vec::Vec;

    use crate::{Bid32, Bid128, Bid256, Compact64, Dpd64, Fixed64, Fixed256, Rounding, Scaled256};

    const MODES: [Rounding; 4] = [
        Rounding::HalfEven,
        Rounding::Floor,
        Rounding::Up,
        Rounding::ZeroFiveUp,
    ];

    /// Compare one pass with the windows on the same inputs. Return how many
    /// samples fit the buffer.
    macro_rules! compare {
        ($t:ty, $limbs:literal, $digits:literal, $spread:literal) => {{
            let mut state = 9u64;
            let mut next = |n: u64| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state % n
            };
            let (mut near, mut total) = (0, 0);
            for i in 0..3000usize {
                let rows = 1 + next(6) as usize;
                let mut sample = || {
                    let digits = 1 + next($digits) as usize;
                    let text = match next(5) {
                        0 => "0".into(),
                        1 => "9".repeat(digits),
                        2 => std::format!("1{}", "0".repeat(digits - 1)),
                        _ => (0..digits)
                            .map(|_| (b'1' + next(9) as u8) as char)
                            .collect(),
                    };
                    let sign = if next(3) == 0 { "-" } else { "" };
                    let e = next($spread) as i64 - $spread / 2;
                    std::format!("{sign}{text}e{e}").parse::<$t>().ok()
                };
                let xs: Option<Vec<$t>> = (0..rows).map(|_| sample()).collect();
                let ws: Option<Vec<$t>> = (0..rows).map(|_| sample()).collect();
                let (Some(xs), Some(ws)) = (xs, ws) else {
                    continue;
                };
                let mode = *MODES.get(i % 4).unwrap();
                total += 1;
                let mut check = |z: Option<_>, want| {
                    if let Some(z) = z {
                        near += 1;
                        assert_eq!(std::format!("{z:?}"), want, "{xs:?} {ws:?} {mode:?}");
                    }
                };
                check(
                    <$t>::near_mean::<false, $limbs>(&xs, &ws, mode),
                    std::format!("{:?}", <$t>::far_mean::<false>(&xs, &ws, mode)),
                );
                check(
                    <$t>::near_mean::<true, $limbs>(&xs, &ws, mode),
                    std::format!("{:?}", <$t>::far_mean::<true>(&xs, &ws, mode)),
                );
                check(
                    <$t>::mean_near::<$limbs>(&xs, mode),
                    std::format!("{:?}", <$t>::mean_far(&xs, mode)),
                );
            }
            (near, 3 * total)
        }};
    }

    #[test]
    fn one_pass_matches_windows() {
        // Every sample fits if the exponents are close.
        macro_rules! close {
            ($($t:ty, $limbs:literal, $digits:literal, $spread:literal;)+) => {$(
                let (near, total) = compare!($t, $limbs, $digits, $spread);
                assert!(near == total && total > 1000, "{near} of {total}");
            )+};
        }
        close!(
            Bid32, 8, 7, 20;
            Dpd64, 8, 16, 20;
            Bid128, 8, 34, 12;
            Bid256, 16, 70, 40;
            Compact64, 8, 16, 20;
            Scaled256, 16, 76, 40;
        );
        let (near, total) = compare!(Fixed64<2>, 8, 8, 2);
        assert!(near == total && total > 1000, "{near} of {total}");
        let (near, total) = compare!(Fixed256<40>, 16, 30, 8);
        assert!(near == total && total > 1000, "{near} of {total}");
        // Some samples need the windows if they are not.
        let (near, total) = compare!(Bid128, 8, 34, 160);
        assert!(near > 1000 && near < total, "{near} of {total}");
        let (near, total) = compare!(Bid256, 16, 70, 300);
        assert!(near > 1000 && near < total, "{near} of {total}");
    }
}
