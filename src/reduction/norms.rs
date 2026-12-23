//! Finite vector norms and square reductions.

use super::{
    Bins, Rounded,
    bins::{Head, trim},
};
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, InterchangeContext,
    Numeric, Rounding, Scaled96, Scaled128, Scaled256, Status,
    bounded::{Value, Wide, greater, mul_digit, product_256, scale_256},
    decompose::formats,
    integer::extend,
};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal, Small};

/// Select the input transform, optional division, and optional square root.
#[derive(Clone, Copy)]
enum Op {
    /// Sum of absolute values.
    L1,
    /// Euclidean length.
    L2,
    /// Largest absolute value.
    Inf,
    /// Unnormalized second moment.
    Squares,
    /// Second moment about zero.
    MeanSquare,
    /// Root mean square.
    Rms,
}
impl Op {
    /// Whether this operation needs a nonzero count.
    const fn average(self) -> bool {
        matches!(self, Self::Rms | Self::MeanSquare)
    }
    /// Whether to take a root before the final rounding.
    const fn root(self) -> bool {
        matches!(self, Self::Rms | Self::L2)
    }
    /// Whether to accumulate squares.
    const fn squares(self) -> bool {
        !matches!(self, Self::L1 | Self::Inf)
    }
}

/// Compare magnitudes, keeping the finer quantum on ties. Equal adjusted
/// exponents bound the scale shift by the difference of digit counts.
const fn larger(a: Value, b: Value) -> Value {
    if a.exact_zero() || b.exact_zero() {
        return if !a.exact_zero() || (b.exact_zero() && a.e < b.e) {
            a
        } else {
            b
        };
    }
    if a.adjusted() != b.adjusted() {
        return if a.adjusted() > b.adjusted() { a } else { b };
    }
    let (fine, coarse) = if a.e < b.e { (a, b) } else { (b, a) };
    if greater(scale_256(coarse.m, (coarse.e - fine.e) as u32), fine.m) {
        coarse
    } else {
        fine
    }
}

/// Bring down two decimal digits. The next root digit is the largest d
/// satisfying (20*root+d)*d <= 100*remainder+pair.
const fn pair(root: Wide, rem: Wide, next: u64) -> (Wide, Wide) {
    let n = mul_digit(rem, 100).wrapping_add(extend(next as u128));
    let ten = mul_digit(root, 10);
    let twice = ten.wrapping_add(ten);
    let mut lo = 0;
    let mut hi = 10;
    let mut rest = n;
    while hi - lo > 1 {
        let d = (lo + hi) / 2;
        let trial = mul_digit(twice.wrapping_add(extend(d as u128)), d);
        if let Some(r) = n.checked_sub(trial) {
            lo = d;
            rest = r;
        } else {
            hi = d;
        }
    }
    (ten.wrapping_add(extend(lo as u128)), rest)
}

/// Ten full bins supply at least 163 digits, even after division by a
/// u64 count has consumed two leading bins. The integer root therefore
/// has at least 82 digits. Lower nonzero bins can only affect stickiness.
#[expect(
    clippy::indexing_slicing,
    reason = "ten root bins and two tail bins in a twelve-bin prefix"
)]
const fn root(h: Head, preferred: i64) -> Value {
    if h.words[0] == 0 {
        return Value::new(false, Wide::ZERO, preferred);
    }
    let first = h.words[0] as u128 * 1_000_000_000_000_000_000 + h.words[1] as u128;
    let start = first.isqrt();
    let mut q = extend(start);
    let mut r = extend(first - start * start);
    let mut i = 2;
    while i < 10 {
        let mut block = h.words[i];
        if block == 0 && r.bit_len() == 0 {
            q = scale_256(q, 9);
        } else {
            let mut power = 10_000_000_000_000_000;
            while power != 0 {
                (q, r) = pair(q, r, block / power);
                block %= power;
                power /= 100;
            }
        }
        i += 1;
    }
    let tail = h.tail || h.words[10] != 0 || h.words[11] != 0 || r.bit_len() != 0;
    trim(
        Value {
            neg: false,
            m: q,
            e: 9 * (h.high - 9),
            tail,
        },
        preferred,
    )
}

/// Declare each operation together with its generic counterparts.
macro_rules! methods {
    ($emit:ident) => {
        $emit!(
            norm_l1,
            norm_l1_round,
            norm_l1_exact,
            try_norm_l1,
            try_norm_l1_round,
            try_norm_l1_exact,
            L1,
            "Sum of absolute values"
        );
        $emit!(
            norm_l2,
            norm_l2_round,
            norm_l2_exact,
            try_norm_l2,
            try_norm_l2_round,
            try_norm_l2_exact,
            L2,
            "Euclidean length"
        );
        $emit!(
            norm_inf,
            norm_inf_round,
            norm_inf_exact,
            try_norm_inf,
            try_norm_inf_round,
            try_norm_inf_exact,
            Inf,
            "Largest absolute value"
        );
        $emit!(
            sum_squares,
            sum_squares_round,
            sum_squares_exact,
            try_sum_squares,
            try_sum_squares_round,
            try_sum_squares_exact,
            Squares,
            "Sum of squares"
        );
        $emit!(
            mean_square,
            mean_square_round,
            mean_square_exact,
            try_mean_square,
            try_mean_square_round,
            try_mean_square_exact,
            MeanSquare,
            "Arithmetic mean of the squares"
        );
        $emit!(
            rms,
            rms_round,
            rms_exact,
            try_rms,
            try_rms_round,
            try_rms_exact,
            Rms,
            "Root mean square"
        );
    };
}

/// Shared public method documentation.
macro_rules! declare {
    ($name:ident,$round:ident,$exact:ident,$t:ident,$tr:ident,$te:ident,$op:ident,$doc:literal) => {
        #[doc=concat!($doc,", rounded once with ties to even.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite inputs, empty averages, excessive expansion and fixed-point overflow.
        fn $t(xs: &[Self]) -> Result<Self, ConversionError>;
        #[doc=concat!($doc,", with explicit rounding and final flags.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite inputs, empty averages, excessive expansion and fixed-point overflow.
        fn $tr(xs: &[Self], mode: Rounding) -> Rounded<Self>;
        #[doc=concat!($doc,", requiring exact representation.")]
        ///
        /// # Errors
        ///
        /// Also rejects irrational, nonterminating and unrepresentable results.
        fn $te(xs: &[Self]) -> Result<Self, ConversionError>;
    };
}

/// Once-rounded reductions of a finite slice. The empty vector has zero
/// length and zero sum of squares. Mean square and RMS require a sample.
/// Roots are rounded in the requested direction, including on subnormals.
/// The arbitrary-precision type uses the default context unless exact
/// evaluation or an explicit context is requested.
///
/// ```
/// use decimal::Bid64;
/// let x = ["3".parse()?, "-4".parse()?];
/// assert_eq!(Bid64::norm_l2_exact(&x)?, "5".parse::<Bid64>()?);
/// assert_eq!(Bid64::norm_l1_exact(&x)?, "7".parse::<Bid64>()?);
/// # Ok::<(),Box<dyn std::error::Error>>(())
/// ```
pub trait DecimalNorm: Sized {
    methods!(declare);
}

/// Use the concrete methods for generic callers.
macro_rules! forward {
    ($name:ident,$round:ident,$exact:ident,$t:ident,$tr:ident,$te:ident,$op:ident,$doc:literal) => {
        fn $t(xs: &[Self]) -> Result<Self, ConversionError> {
            Self::$name(xs)
        }
        fn $tr(xs: &[Self], mode: Rounding) -> Rounded<Self> {
            Self::$round(xs, mode)
        }
        fn $te(xs: &[Self]) -> Result<Self, ConversionError> {
            Self::$exact(xs)
        }
    };
}

/// One set of concrete const methods for every bounded format.
macro_rules! concrete {
    ($name:ident,$round:ident,$exact:ident,$t:ident,$tr:ident,$te:ident,$op:ident,$doc:literal) => {
        #[doc=concat!($doc,", rounded once with ties to even.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite inputs, empty averages and fixed-point overflow.
        pub const fn $name(xs: &[Self]) -> Result<Self, ConversionError> {
            match Self::$round(xs, Rounding::HalfEven) {
                Ok((n, _)) => Ok(n),
                Err(e) => Err(e),
            }
        }
        #[doc=concat!($doc,", with explicit rounding and final flags.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite inputs, empty averages and fixed-point overflow.
        pub const fn $round(xs: &[Self], mode: Rounding) -> Rounded<Self> {
            Self::norm_result(xs, Op::$op, mode)
        }
        #[doc=concat!($doc,", requiring an exact answer.")]
        ///
        /// # Errors
        ///
        /// Also rejects irrational, nonterminating and unrepresentable results.
        pub const fn $exact(xs: &[Self]) -> Result<Self, ConversionError> {
            exact!(Self::$round(xs, Rounding::HalfEven))
        }
    };
}

/// Compile slice access per type, sharing the carry and root arithmetic.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Scan validated magnitudes in exponent windows, divide only for
            /// averages and retain the remainder through the root operation.
            const fn norm_result(xs:&[Self],op:Op,mode:Rounding)->Rounded<Self>{
                if xs.is_empty() {
                    return if op.average(){Err(ConversionError::Invalid)}else{Ok((Self::ZERO,Status::EMPTY))};
                }
                let mut low=i64::MAX;
                let mut largest=Value::new(false,Wide::ZERO,i64::MAX);
                let mut rest=xs;
                while let [x,tail @ ..]=rest {
                    let Some(v)=x.finite_value() else {return Err(ConversionError::NonFinite)};
                    if v.e<low {low=v.e;}
                    if matches!(op,Op::Inf){largest=larger(largest,Value{neg:false,..v});}
                    rest=tail;
                }
                if matches!(op,Op::Inf){return Self::finish_reduction(largest,mode);}
                let preferred=if op.squares(){2*low}else{low};
                let mut bins=Bins::new(preferred);
                loop {
                    let mut rest=xs;
                    while let [x,tail @ ..]=rest {
                        if let Some(v)=x.finite_value(){
                            bins.add(if op.squares(){
                                Value::new(false,product_256(v.m,v.m),2*v.e)
                            } else {Value{neg:false,..v}});
                        }
                        rest=tail;
                    }
                    if !bins.advance(){break;}
                }
                let mut h=bins.finish(1,mode).0;
                if op.average(){h=h.divide(xs.len() as u64);}
                let v=if op.root(){root(h,low)}else{h.value(false,preferred)};
                Self::finish_reduction(v,mode)
            }
            methods!(concrete);
        }
        impl$(<$(const $s:i16),+>)? DecimalNorm for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {methods!(forward);}
    };
}
formats!(bounded);

/// Record final flags for native IEEE reductions.
macro_rules! interchange {
    ($name:ident,$round:ident,$exact:ident,$t:ident,$tr:ident,$te:ident,$op:ident,$doc:literal) => {
        #[doc=concat!($doc,", recording the final conditions.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite inputs and empty averages.
        pub fn $name<T: crate::DecimalInterchange + DecimalNorm>(
            &mut self,
            xs: &[T],
        ) -> Result<T, ConversionError> {
            Ok(self.record(T::$tr(xs, self.rounding)?))
        }
    };
}
impl InterchangeContext {
    methods!(interchange);
}

/// Context-free arbitrary-precision calls use the same default as means.
#[cfg(feature = "alloc")]
macro_rules! decimal {
    ($name:ident,$round:ident,$exact:ident,$t:ident,$tr:ident,$te:ident,$op:ident,$doc:literal) => {
        #[doc=concat!($doc,", at the default precision.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite inputs, empty averages and excessive expansion.
        pub fn $name(xs: &[Self]) -> Result<Self, ConversionError> {
            let mut cx = Context::DEFAULT;
            cx.$name(xs)
        }
        #[doc=concat!($doc,", with directed rounding at default precision.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite inputs, empty averages and excessive expansion.
        pub fn $round(xs: &[Self], mode: Rounding) -> Rounded<Self> {
            let mut cx = Context::DEFAULT.with_rounding(mode);
            Ok((cx.$name(xs)?, cx.status()))
        }
        #[doc=concat!($doc,", requiring an exact answer.")]
        ///
        /// # Errors
        ///
        /// Also rejects irrational, nonterminating and unrepresentable results.
        pub fn $exact(xs: &[Self]) -> Result<Self, ConversionError> {
            let mut cx = Context::UNLIMITED;
            cx.$name(xs)
        }
    };
}
#[cfg(feature = "alloc")]
impl Decimal {
    methods!(decimal);
}
#[cfg(feature = "alloc")]
impl DecimalNorm for Decimal {
    methods!(forward);
}

/// Use the caller's precision, rounding and sticky flags.
#[cfg(feature = "alloc")]
macro_rules! context {
    ($name:ident,$round:ident,$exact:ident,$t:ident,$tr:ident,$te:ident,$op:ident,$doc:literal) => {
        #[doc=concat!($doc,", rounding only the final value.")]
        ///
        /// # Errors
        ///
        /// Rejects nonfinite inputs, empty averages, excessive expansion
        /// and inexact results in an exact context.
        pub fn $name(&mut self, xs: &[Decimal]) -> Result<Decimal, ConversionError> {
            self.vector(xs, Op::$op)
        }
    };
}

#[cfg(feature = "alloc")]
impl Context {
    methods!(context);

    /// Keep both remainders until final rounding. The radicand exponent
    /// is even because every squared input has an even exponent.
    fn vector(&mut self, xs: &[Decimal], op: Op) -> Result<Decimal, ConversionError> {
        use super::big::{Total, ratio};
        if xs.is_empty() {
            return if op.average() {
                Err(ConversionError::Invalid)
            } else {
                Ok(Decimal::ZERO)
            };
        }
        let mut total = Total::new();
        let mut largest = None;
        for x in xs {
            if !x.is_finite() {
                return Err(ConversionError::NonFinite);
            }
            if matches!(op, Op::Inf) {
                if largest.is_none_or(|a: &Decimal| {
                    x.cmp_mag(a).is_gt() || (x.cmp_mag(a).is_eq() && x.exp < a.exp)
                }) {
                    largest = Some(x);
                }
            } else if op.squares() {
                total.push(&Decimal::raw(false, x.coeff.mul(&x.coeff), 2 * x.exp))?;
            } else {
                total.push(&x.abs())?;
            }
        }
        let mut sum = if let Some(x) = largest {
            x.abs()
        } else {
            total.finish(self.rounding)
        };
        let count = if op.average() { xs.len() as u128 } else { 1 };
        if matches!(op, Op::MeanSquare) {
            return ratio(self, sum, Decimal::raw(false, Small(count), 0));
        }
        let mut sticky = false;
        if op.root() {
            // A terminating denominator divides 10^64 after removing
            // common factors. Otherwise request at least one guard digit.
            let extra = if self.exact {
                64
            } else {
                (2 * (self.p + 1) + count.ilog10() as usize + 1)
                    .saturating_sub(sum.precision())
                    .div_ceil(2)
            };
            let (n, r) = sum.coeff.scaled_div(&Small(count), 2 * extra);
            let mut q = match &n {
                Small(m) => Small(m.isqrt()),
                _ => n.big().sqrt().into(),
            };
            sticky = r != Small(0) || q.mul(&q) != n;
            if self.exact && sticky {
                return Err(ConversionError::Inexact);
            }
            let mut e = sum.exp / 2 - extra as i64;
            if !sticky {
                e += if q == Small(0) { extra } else { q.strip(extra) } as i64;
            }
            sum = Decimal::raw(false, q, e);
        }
        let z = self.finish(sum, sticky);
        if self.exact && !z.is_finite() {
            Err(ConversionError::Range)
        } else {
            Ok(z)
        }
    }
}
