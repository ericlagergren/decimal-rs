//! Compute n Σxy − Σx Σy before either division. Terms can cancel across
//! the entire input range, so no leading prefix is taken until subtraction.
use super::{
    Bins, Rounded,
    bins::{Block, Head},
};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal, Small};
use crate::{
    ConversionError, InterchangeContext, Rounding, Status,
    bounded::{Value, product_256},
    integer::extend,
};

/// Choose the denominator of a centered second moment.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Population {
    /// All observations. Divide by n.
    Entire,
    /// Estimate from a sample. Divide by n − 1.
    Sample,
}

impl Population {
    /// Denominator after forming the unnormalized sum of deviations.
    const fn divisor(self, n: u64) -> Option<u64> {
        match self {
            Self::Entire if n > 0 => Some(n),
            Self::Sample if n > 1 => Some(n - 1),
            _ => None,
        }
    }
}

/// A centered moment with its denominator already applied. Keep the
/// unrounded head separate from the destination type.
struct Moment {
    /// Leading radix digits plus sticky information.
    head: Head,
    /// Sign of a nonzero covariance.
    neg: bool,
    /// Sum of the finest input exponents.
    preferred: i64,
}

impl Moment {
    /// Both divisions operate on integer prefixes and propagate their
    /// remainders. At least six complete leading bins survive both cuts.
    const fn new(bins: &Bins, n: u64, divisor: u64, preferred: i64) -> Self {
        let (head, neg) = bins.finish(1, Rounding::HalfEven);
        Self {
            head: head.divide(n).divide(divisor),
            neg,
            preferred,
        }
    }

    /// The two axes coincide, so the preferred exponent is even.
    const fn std_dev(self) -> Value {
        super::norms::root(self.head, self.preferred / 2)
    }

    /// Narrow only after exact cancellation and division.
    const fn value(self) -> Value {
        self.head.value(self.neg, self.preferred)
    }
}

/// The magnitude of a block entry is below 10^18 * 2^64. The
/// translated fast path also supplies at most 128 bits per operand.
const fn term(dst: &mut Bins, a: i128, b: i128, exp: i64, subtract: bool) {
    if a != 0 && b != 0 {
        let m = product_256(extend(a.unsigned_abs()), extend(b.unsigned_abs()));
        dst.add(Value::new((a < 0) ^ (b < 0) ^ subtract, m, exp));
    }
}

/// The larger of two positions.
const fn larger(a: i64, b: i64) -> i64 {
    if a > b { a } else { b }
}

/// Extract a signed coefficient, or request the unbounded-span path.
#[inline]
const fn compact(v: Value) -> Option<i128> {
    let [lo, hi, 0, 0, 0, 0, 0, 0] = v.m.into_limbs() else {
        return None;
    };
    match crate::fixed::signed(lo as u128 | ((hi as u128) << 64), v.neg) {
        Ok(n) => Some(n),
        Err(_) => None,
    }
}

impl<const N: usize> Block<N> {
    /// Contribute n times this block of the dot product.
    #[expect(clippy::indexing_slicing, reason = "used never exceeds block capacity")]
    const fn times_count(&self, dst: &mut Bins, n: u64) {
        let mut i = 0;
        while i < self.used {
            term(
                dst,
                self.bins[i],
                n as i128,
                18 * (self.low + i as i64),
                false,
            );
            i += 1;
        }
    }
}

/// Visit only occupied blocks, retaining a bounded stack even at the
/// opposite extremes of a runtime scale.
const WIDTH: usize = 16;

/// Columns of either axis held during one pass of a wide centered moment.
/// More of them mean fewer scans of the input but a larger stack frame.
const HELD: usize = 128;

/// Bins that a term can reach from its own position. Totals are below
/// 10^18 * 2^64, so a product of two has at most 75 digits.
const REACH: i64 = 5;

/// Public methods shared by the slice, trait and context implementations.
macro_rules! operations {
    ($emit:ident) => {
        $emit!(
            variance,
            variance_round,
            variance_exact,
            try_variance,
            try_variance_round,
            try_variance_exact,
            "Variance",
            xs
        );
        $emit!(
            std_dev,
            std_dev_round,
            std_dev_exact,
            try_std_dev,
            try_std_dev_round,
            try_std_dev_exact,
            "Standard deviation computed before rounding the variance",
            xs
        );
        $emit!(
            covariance,
            covariance_round,
            covariance_exact,
            try_covariance,
            try_covariance_round,
            try_covariance_exact,
            "Covariance",
            xs,
            ys
        );
    };
}

/// Univariate operations use the same observations for both axes.
macro_rules! second {
    ($xs:ident) => {
        $xs
    };
    ($xs:ident, $ys:ident) => {
        $ys
    };
}

/// Generic API for reductions using a population or sample denominator.
macro_rules! declare {
    ($name:ident,$round:ident,$exact:ident,$t:ident,$tr:ident,$te:ident,$doc:literal,$($xs:ident),+) => {
        #[doc=concat!($doc," with ties to even.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite, mismatched or insufficient observations and range errors.
        fn $t($($xs:&[Self],)+ population:Population)->Result<Self,ConversionError>;
        #[doc=concat!($doc," with explicit rounding and final flags.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite, mismatched or insufficient observations and range errors.
        fn $tr($($xs:&[Self],)+ population:Population,mode:Rounding)->Rounded<Self>;
        #[doc=concat!($doc," requiring exact representation.")]
        ///
        /// # Errors
        ///
        /// Also rejects an inexact result.
        fn $te($($xs:&[Self],)+ population:Population)->Result<Self,ConversionError>;
    };
}

/// Once-rounded centered statistics on finite data. Population statistics
/// require at least one observation and sample statistics at least two.
/// Covariance pairs observations by index and requires equal lengths.
///
/// ```
/// use decimal::{Fixed64, Population};
/// type T = Fixed64<0>;
/// let xs = [T::from_raw(10), T::from_raw(14)];
/// assert_eq!(T::variance_exact(&xs, Population::Entire)?.raw(), 4);
/// assert_eq!(T::variance_exact(&xs, Population::Sample)?.raw(), 8);
/// # Ok::<(), decimal::ConversionError>(())
/// ```
pub trait DecimalMoments: Sized {
    operations!(declare);
}

/// Generic callers see the concrete implementation.
macro_rules! forward {
    ($name:ident,$round:ident,$exact:ident,$t:ident,$tr:ident,$te:ident,$doc:literal,$($xs:ident),+) => {
        fn $t($($xs:&[Self],)+ p:Population)->Result<Self,ConversionError>{ Self::$name($($xs,)+p) }
        fn $tr($($xs:&[Self],)+ p:Population,m:Rounding)->Rounded<Self>{ Self::$round($($xs,)+p,m) }
        fn $te($($xs:&[Self],)+ p:Population)->Result<Self,ConversionError>{ Self::$exact($($xs,)+p) }
    };
}

/// Variance and standard deviation use the same observations on both axes.
macro_rules! columns {
    (covariance) => {
        3
    };
    ($other:ident) => {
        2
    };
}

/// Select the final projection without rounding a variance on the way to a root.
macro_rules! project {
    (std_dev,$moment:ident) => {
        $moment.std_dev()
    };
    ($other:ident,$moment:ident) => {
        $moment.value()
    };
}

/// Use const scalar decoding and destination rounding for all bounded formats.
macro_rules! concrete {
    ($name:ident,$round:ident,$exact:ident,$t:ident,$tr:ident,$te:ident,$doc:literal,$first:ident $(,$other:ident)?) => {
        #[doc=concat!($doc," with ties to even.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite, mismatched or insufficient observations and fixed-point overflow.
        pub const fn $name($first:&[Self],$($other:&[Self],)?p:Population)->Result<Self,ConversionError>{
            match Self::$round($first,$($other,)?p,Rounding::HalfEven) {
                Ok((x,_))=>Ok(x),Err(e)=>Err(e)
            }
        }
        #[doc=concat!($doc," with explicit rounding and final flags.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite, mismatched or insufficient observations and fixed-point overflow.
        pub const fn $round($first:&[Self],$($other:&[Self],)?p:Population,mode:Rounding)->Rounded<Self>{
            match Self::centered::<{columns!($name)}>($first,second!($first $(,$other)?),p) {
                Ok(moment)=>Self::finish_reduction(project!($name,moment),mode),
                Err(e)=>Err(e),
            }
        }
        #[doc=concat!($doc," requiring exact representation.")]
        ///
        /// # Errors
        ///
        /// Also rejects an inexact result.
        pub const fn $exact($first:&[Self],$($other:&[Self],)?p:Population)->Result<Self,ConversionError>{
            exact!(Self::$round($first,$($other,)?p,Rounding::HalfEven))
        }
    };
}

/// Validate and scan the slices without converting through a heap-backed type.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Translation leaves the centered numerator unchanged. Subtract
            /// the first pair before multiplying, so a large common offset
            /// does not force wide intermediates. Retry on any overflow.
            const fn translated(xs:&[Self],ys:&[Self],divisor:u64)->Option<Moment>{
                let n=xs.len() as u64;
                let (Some((first,mut left)),Some((second,mut right)))=(xs.split_first(),ys.split_first()) else {return None};
                let (Some(a),Some(b))=(first.finite_value(),second.finite_value()) else {return None};
                let (Some(ax),Some(by))=(compact(a),compact(b)) else {return None};
                let (mut sx,mut sy,mut dot)=(0i128,0i128,0i128);
                while let ([x,xs @ ..],[y,ys @ ..])=(left,right) {
                    let (Some(x),Some(y))=(x.finite_value(),y.finite_value()) else {return None};
                    if x.e!=a.e || y.e!=b.e {return None;}
                    let (Some(x),Some(y))=(compact(x),compact(y)) else {return None};
                    let (Some(dx),Some(dy))=(x.checked_sub(ax),y.checked_sub(by)) else {return None};
                    let Some(product)=dx.checked_mul(dy) else {return None};
                    let (Some(u),Some(v),Some(w))=(sx.checked_add(dx),sy.checked_add(dy),dot.checked_add(product)) else {return None};
                    (sx,sy,dot)=(u,v,w);
                    (left,right)=(xs,ys);
                }
                let e=a.e+b.e;
                let mut out=Bins::new(e);
                term(&mut out,dot,n as i128,e,false);
                term(&mut out,sx,sy,e,true);
                // Two products of at most 256 bits at one common exponent.
                out.advance();
                Some(Moment::new(&out,n,divisor,e))
            }

            /// Retain the full quantum range during the existing validation pass.
            const fn moment_span(mut xs:&[Self])->Result<(i64,i64),ConversionError>{
                let mut high=i64::MIN;
                let mut low=i64::MAX;
                while let [x,rest @ ..]=xs {
                    let Some(v)=x.finite_value() else {return Err(ConversionError::NonFinite)};
                    if v.e<low {low=v.e;}
                    if v.e>high {high=v.e;}
                    xs=rest;
                }
                Ok((low,high))
            }

            /// Accumulate one block of a sum or dot product.
            const fn moment_block(mut xs:&[Self],mut ys:&[Self],low:i64)->Block<WIDTH>{
                let mut block=Block::new(low);
                while let [x,rest @ ..]=xs {
                    let Some(mut v)=x.finite_value() else {break};
                    if let [y,tail @ ..]=ys {
                        let Some(w)=y.finite_value() else {break};
                        v=Value::new(v.neg ^ w.neg,product_256(v.m,w.m),v.e+w.e);
                        ys=tail;
                    }
                    block.add(v);
                    xs=rest;
                }
                block
            }

            /// Keep the sparse columns in a separate frame. On exhaustion
            /// the caller still has both original slices for exact replay.
            #[inline(never)]
            const fn sparse_moment<const K:usize>(
                mut xs:&[Self],mut ys:&[Self],p:Population,
            )->Option<Moment>{
                let mut state=State::<WIDTH,K>::EMPTY;
                while let ([x,xt @ ..],[y,yt @ ..])=(xs,ys) {
                    let Some(a)=x.finite_value() else{return None};
                    let b=if K==2 {a} else {
                        let Some(v)=y.finite_value() else{return None};
                        v
                    };
                    if state.push(a,b).is_err(){return None;}
                    (xs,ys)=(xt,yt);
                }
                match state.finish(p){Ok(z)=>Some(z),Err(_)=>None}
            }

            /// Sum the values into the lowest occupied positions from `low` on.
            const fn moment_columns(mut xs:&[Self],low:i64)->Column<HELD>{
                // Nearby scales fit one block, which needs no sorting.
                let block=Self::moment_block(xs,&[],low);
                if block.next==i64::MAX {return Column::dense(&block);}
                let mut out=Column::EMPTY;
                while let [x,rest @ ..]=xs {
                    let Some(v)=x.finite_value() else {break};
                    out.admit(v,low);
                    xs=rest;
                }
                out
            }

            /// Replay the products that overlap each output window. A pass
            /// scans either axis once per [`HELD`] columns, not once per
            /// pair of columns, and leaves out pairs in other windows.
            #[inline(never)]
            const fn wide_moment(xs:&[Self],ys:&[Self],(lx,ly):(i64,i64),hy:i64,n:u64)->Bins{
                let mut out=Bins::new(18*(lx+ly));
                // Alignment included, a value spans at most ten bins.
                let top=hy.div_euclid(18)+9;
                loop {
                    let (low,end)=out.window();
                    let reach=low+1-REACH;
                    let mut k=larger(lx+ly,reach);
                    while k!=i64::MAX {
                        if k>=end {out.later(k);break;}
                        let dot=Self::moment_block(xs,ys,k);
                        dot.times_count(&mut out,n);
                        k=dot.next;
                    }
                    let mut i=larger(lx,reach-top);
                    loop {
                        let a=Self::moment_columns(xs,i);
                        let Some((first,last))=a.ends() else {break};
                        if first+ly>=end {out.later(first+ly);break;}
                        let mut j=larger(ly,reach-last);
                        loop {
                            let b=Self::moment_columns(ys,j);
                            a.subtract_product(&mut out,&b);
                            match b.ends() {
                                Some((_,up)) if b.full() && first+up<end => j=up+1,
                                _ => break,
                            }
                        }
                        if !a.full() {break;}
                        i=last+1;
                    }
                    if !out.advance(){return out;}
                }
            }

            /// Distribute the product over exact input windows. For nearby
            /// scales each sum and the dot product require one pass each.
            const fn centered<const K:usize>(xs:&[Self],ys:&[Self],p:Population)->Result<Moment,ConversionError>{
                let n=xs.len() as u64;
                let Some(divisor)=p.divisor(n) else {return Err(ConversionError::Invalid)};
                if xs.len()!=ys.len() {return Err(ConversionError::Invalid);}
                if let Some(z)=Self::translated(xs,ys,divisor){return Ok(z);}
                let (ex,hx)=match Self::moment_span(xs){Ok(v)=>v,Err(e)=>return Err(e)};
                let (ey,hy)=if K==2 {(ex,hx)}else{
                    match Self::moment_span(ys){Ok(v)=>v,Err(e)=>return Err(e)}
                };
                // One full block of separation forces multiple passes for
                // nonzero terms. Actual occupied digits determine capacity.
                if (hx-ex>=18*WIDTH as i64 || hy-ey>=18*WIDTH as i64)
                    && let Some(z)=Self::sparse_moment::<K>(xs,ys,p){
                    return Ok(z);
                }
                let (lx,ly)=(ex.div_euclid(18),ey.div_euclid(18));
                let out=Self::wide_moment(xs,ys,(lx,ly),hy,n);
                Ok(Moment::new(&out,n,divisor,ex+ey))
            }
            operations!(concrete);
        }
        impl$(<$(const $s:i16),+>)? DecimalMoments for crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            operations!(forward);
        }
    };
}
crate::decompose::formats!(bounded);

/// Record the flags of the final operation alone.
macro_rules! ieee {
    ($name:ident,$round:ident,$exact:ident,$t:ident,$tr:ident,$te:ident,$doc:literal,$($xs:ident),+) => {
        #[doc=concat!($doc,", recording final flags.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite, mismatched or insufficient observations.
        pub fn $name<T:crate::DecimalInterchange+DecimalMoments>(&mut self,$($xs:&[T],)+ p:Population)->Result<T,ConversionError>{
            Ok(self.record(T::$tr($($xs,)+p,self.rounding)?))
        }
    };
}
impl InterchangeContext {
    operations!(ieee);
}

/// Delegate arbitrary-precision operations to a context with explicit policy.
#[cfg(feature = "alloc")]
macro_rules! decimal {
    ($name:ident,$round:ident,$exact:ident,$t:ident,$tr:ident,$te:ident,$doc:literal,$($xs:ident),+) => {
        #[doc=concat!($doc," at default precision.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite, mismatched or insufficient observations and excessive expansion.
        pub fn $name($($xs:&[Self],)+p:Population)->Result<Self,ConversionError>{
            let mut cx=Context::DEFAULT;
            cx.$name($($xs,)+p)
        }
        #[doc=concat!($doc," with explicit rounding at default precision.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite, mismatched or insufficient observations and excessive expansion.
        pub fn $round($($xs:&[Self],)+p:Population,mode:Rounding)->Rounded<Self>{
            let mut cx=Context::DEFAULT.with_rounding(mode);
            Ok((cx.$name($($xs,)+p)?,cx.status()))
        }
        #[doc=concat!($doc," requiring exact representation.")]
        ///
        /// # Errors
        ///
        /// Also rejects an inexact result.
        pub fn $exact($($xs:&[Self],)+p:Population)->Result<Self,ConversionError>{
            let mut cx=Context::UNLIMITED;
            cx.$name($($xs,)+p)
        }
    };
}
#[cfg(feature = "alloc")]
impl Decimal {
    operations!(decimal);
}
#[cfg(feature = "alloc")]
impl DecimalMoments for Decimal {
    operations!(forward);
}

#[cfg(feature = "alloc")]
impl Context {
    /// Variance at the current precision, rounding once after centering.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite or insufficient observations, excessive expansion
    /// and inexact results in an unlimited context.
    pub fn variance(&mut self, xs: &[Decimal], p: Population) -> Result<Decimal, ConversionError> {
        self.covariance(xs, xs, p)
    }

    /// Standard deviation, retaining the division and square root remainders.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite or insufficient observations, excessive expansion
    /// and inexact results in an unlimited context.
    pub fn std_dev(&mut self, xs: &[Decimal], p: Population) -> Result<Decimal, ConversionError> {
        let (sum, count) = centered_decimal(xs, xs, p)?;
        self.root_ratio(sum, count)
    }

    /// Covariance at the current precision, rounding once after centering.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite, mismatched or insufficient observations, excessive
    /// expansion and inexact results in an unlimited context.
    pub fn covariance(
        &mut self,
        xs: &[Decimal],
        ys: &[Decimal],
        p: Population,
    ) -> Result<Decimal, ConversionError> {
        let (sum, count) = centered_decimal(xs, ys, p)?;
        super::big::ratio(self, sum, Decimal::raw(false, Small(count), 0))
    }
}

/// Preserve the complete coefficients through subtraction. Neither a
/// low-precision context nor an intermediate exponent limit may round a sum.
#[cfg(feature = "alloc")]
fn centered_decimal(
    xs: &[Decimal],
    ys: &[Decimal],
    p: Population,
) -> Result<(Decimal, u128), ConversionError> {
    use super::big::Total;
    let n = xs.len() as u64;
    let d = p.divisor(n).ok_or(ConversionError::Invalid)?;
    if xs.len() != ys.len() {
        return Err(ConversionError::Invalid);
    }
    let (mut sx, mut sy, mut dot) = (Total::new(), Total::new(), Total::new());
    for (x, y) in xs.iter().zip(ys) {
        sx.push(x)?;
        sy.push(y)?;
        dot.push(&Decimal::raw(
            x.neg ^ y.neg,
            x.coeff.mul(&y.coeff),
            x.exp + y.exp,
        ))?;
    }
    let a = sx.finish(Rounding::HalfEven);
    let b = sy.finish(Rounding::HalfEven);
    let c = dot.finish(Rounding::HalfEven);
    let mut result = Total::new();
    result.push(&Decimal::raw(c.neg, c.coeff.mul(&Small(n as u128)), c.exp))?;
    result.push(&Decimal::raw(
        !(a.neg ^ b.neg),
        a.coeff.mul(&b.coeff),
        a.exp + b.exp,
    ))?;
    let mut sum = result.finish(Rounding::HalfEven);
    if sum.is_zero() {
        sum.neg = false;
    }
    Ok((sum, n as u128 * d as u128))
}

mod stream;
use stream::{Column, State};
pub use stream::{ExactCovariance, ExactVariance, SparseDot, SparseSum};
