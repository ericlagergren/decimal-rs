//! Sparse fixed-capacity streaming states. Capacity tracks occupied
//! decimal positions, including positions whose terms later cancel.
mod sparse;
use core::marker::PhantomData;

pub use sparse::{SparseDot, SparseSum};

use super::{Moment, Population, REACH, term};
use crate::{
    ConversionError, DecimalMoments, Rounding, Status,
    bounded::{Value, product_256},
    reduction::{Bins, Rounded, bins::Block},
};

/// Separate arrays avoid per-slot padding on targets with 16-byte i128 alignment.
/// Only the first `used` entries are live, each with a distinct radix position.
#[derive(Clone, Debug)]
pub(super) struct Column<const N: usize> {
    /// Signed totals. An accepted row adds less than 10^18 per position.
    digits: [i128; N],
    /// Exponents in powers of 10^18.
    positions: [i64; N],
    /// Number of positions ever occupied by a nonzero term.
    used: usize,
}

impl<const N: usize> Column<N> {
    /// No input digits.
    pub(super) const EMPTY: Self = Self {
        digits: [0; N],
        positions: [0; N],
        used: 0,
    };

    /// Locate an existing position or the first free slot.
    #[expect(clippy::indexing_slicing, reason = "used never exceeds capacity")]
    const fn locate(&self, k: i64) -> usize {
        let mut i = 0;
        while i < self.used {
            if self.positions[i] == k {
                break;
            }
            i += 1;
        }
        i
    }

    /// Preflight all positions before changing any of the columns.
    #[expect(clippy::indexing_slicing, reason = "used never exceeds capacity")]
    const fn fits<const M: usize>(&self, rhs: &Column<M>) -> bool {
        if rhs.used <= N - self.used {
            return true;
        }
        let mut free = N - self.used;
        let mut i = 0;
        while i < rhs.used {
            if self.locate(rhs.positions[i]) == self.used {
                if free == 0 {
                    return false;
                }
                free -= 1;
            }
            i += 1;
        }
        true
    }

    /// Count and capacity were checked across all columns. Even u64::MAX
    /// times a radix digit is below 2^124, so adding signed totals is exact.
    #[expect(clippy::indexing_slicing, reason = "fits reserves each new position")]
    const fn combine<const M: usize>(&mut self, rhs: &Column<M>) {
        let mut i = 0;
        while i < rhs.used {
            let k = rhs.positions[i];
            let slot = self.locate(k);
            if slot == self.used {
                self.positions[slot] = k;
                self.used += 1;
            }
            self.digits[slot] += rhs.digits[i];
            i += 1;
        }
    }
}

/// Columns of a slice in increasing order of position, for replaying a
/// moment that has too many of them. These never mix with [`Self::combine`],
/// which appends new positions in input order.
impl<const N: usize> Column<N> {
    /// Occupied bins of a block, which holds no more of them than this.
    #[expect(clippy::indexing_slicing, reason = "used never exceeds capacity")]
    pub(super) const fn dense<const M: usize>(block: &Block<M>) -> Self {
        const { assert!(M <= N) };
        let mut out = Self::EMPTY;
        let mut i = 0;
        while i < block.used {
            if block.bins[i] != 0 {
                out.positions[out.used] = block.low + i as i64;
                out.digits[out.used] = block.bins[i];
                out.used += 1;
            }
            i += 1;
        }
        out
    }

    /// Add the digits of one value at positions from `low` on. When there
    /// are too many positions, only the lowest are kept.
    #[expect(clippy::indexing_slicing, reason = "used never exceeds capacity")]
    pub(super) const fn admit(&mut self, x: Value, low: i64) {
        let k = x.e.div_euclid(18);
        if k + 10 <= low || (self.full() && k > self.positions[N - 1]) {
            return;
        }
        let row = Column::single(x);
        let mut i = 0;
        while i < row.used {
            if row.positions[i] >= low {
                self.insert(row.positions[i], row.digits[i]);
            }
            i += 1;
        }
    }

    /// Add to a position, dropping the highest one if there is no room. The
    /// kept positions only get lower, so that one never returns.
    #[expect(clippy::indexing_slicing, reason = "used never exceeds capacity")]
    const fn insert(&mut self, k: i64, digit: i128) {
        let mut slot = self.used;
        while slot > 0 && self.positions[slot - 1] > k {
            slot -= 1;
        }
        if slot > 0 && self.positions[slot - 1] == k {
            self.digits[slot - 1] += digit;
            return;
        }
        if slot == N {
            return;
        }
        if self.used < N {
            self.used += 1;
        }
        let mut i = self.used - 1;
        while i > slot {
            self.positions[i] = self.positions[i - 1];
            self.digits[i] = self.digits[i - 1];
            i -= 1;
        }
        self.positions[slot] = k;
        self.digits[slot] = digit;
    }

    /// Whether positions above the last one may be missing.
    pub(super) const fn full(&self) -> bool {
        self.used == N
    }

    /// Lowest and highest position.
    #[expect(clippy::indexing_slicing, reason = "used never exceeds capacity")]
    pub(super) const fn ends(&self) -> Option<(i64, i64)> {
        if self.used == 0 {
            None
        } else {
            Some((self.positions[0], self.positions[self.used - 1]))
        }
    }

    /// Subtract the products that overlap the current window, and ask for
    /// the next window that any of the others needs.
    #[expect(clippy::indexing_slicing, reason = "used never exceeds capacity")]
    pub(super) const fn subtract_product(&self, dst: &mut Bins, rhs: &Self) {
        let (low, end) = dst.window();
        let mut i = 0;
        while i < self.used {
            let mut j = 0;
            while j < rhs.used {
                let k = self.positions[i] + rhs.positions[j];
                if k >= end {
                    dst.later(k);
                    break;
                }
                if k + REACH > low {
                    term(dst, self.digits[i], rhs.digits[j], 18 * k, true);
                }
                j += 1;
            }
            i += 1;
        }
    }
}

impl Column<10> {
    /// A full product has at most 154 digits and alignment adds at most
    /// 17 more, so ten radix digits suffice for any individual input.
    const fn single(x: Value) -> Self {
        let mut block = Block::<10>::new(x.e.div_euclid(18));
        block.add(x);
        Self::dense(&block)
    }
}

/// Two columns for variance, three for covariance. Keep the dot product
/// first and the x sum second. For variance the y sum aliases the x sum.
#[derive(Clone, Debug)]
pub(super) struct State<const N: usize, const K: usize> {
    /// Exact signed columns.
    columns: [Column<N>; K],
    /// Number of accepted observations.
    len: u64,
    /// Finest x exponent, even when a term is zero.
    ex: i64,
    /// Finest y exponent.
    ey: i64,
}

impl<const N: usize, const K: usize> State<N, K> {
    /// Initial exponents are sentinels until the first accepted observation.
    pub(super) const EMPTY: Self = Self {
        columns: [const { Column::EMPTY }; K],
        len: 0,
        ex: i64::MAX,
        ey: i64::MAX,
    };

    /// Apply the same transaction for one input or a previously accumulated shard.
    #[expect(
        clippy::indexing_slicing,
        reason = "the two arrays have the same K columns"
    )]
    const fn merge<const M: usize>(&mut self, rhs: &State<M, K>) -> Result<(), ConversionError> {
        let Some(len) = self.len.checked_add(rhs.len) else {
            return Err(ConversionError::Range);
        };
        let mut i = 0;
        while i < K {
            if !self.columns[i].fits(&rhs.columns[i]) {
                return Err(ConversionError::Range);
            }
            i += 1;
        }
        self.len = len;
        if rhs.ex < self.ex {
            self.ex = rhs.ex;
        }
        if rhs.ey < self.ey {
            self.ey = rhs.ey;
        }
        let mut i = 0;
        while i < K {
            self.columns[i].combine(&rhs.columns[i]);
            i += 1;
        }
        Ok(())
    }

    /// Expand only a single observation. No copy of the accumulated bins
    /// is needed, even if the caller selected a large capacity.
    pub(super) const fn push(&mut self, x: Value, y: Value) -> Result<(), ConversionError> {
        let mut row = State::<10, K>::EMPTY;
        row.len = 1;
        row.ex = x.e;
        row.ey = y.e;
        row.columns[0] =
            Column::single(Value::new(x.neg ^ y.neg, product_256(x.m, y.m), x.e + y.e));
        row.columns[1] = Column::single(x);
        if K == 3 {
            row.columns[2] = Column::single(y);
        }
        self.merge(&row)
    }

    /// Replay sparse columns into the same signed output windows as slices.
    #[expect(
        clippy::indexing_slicing,
        reason = "K is two or three and each loop stops at used"
    )]
    pub(super) const fn finish(&self, p: Population) -> Result<Moment, ConversionError> {
        let Some(d) = p.divisor(self.len) else {
            return Err(ConversionError::Invalid);
        };
        let (dot, x, y) = (&self.columns[0], &self.columns[1], &self.columns[K - 1]);
        let mut out = Bins::new(18 * (self.ex.div_euclid(18) + self.ey.div_euclid(18)));
        loop {
            let mut i = 0;
            while i < dot.used {
                term(
                    &mut out,
                    dot.digits[i],
                    self.len as i128,
                    18 * dot.positions[i],
                    false,
                );
                i += 1;
            }
            let mut i = 0;
            while i < x.used {
                // For variance, x and y alias the same column. Each
                // off-diagonal pair has the same sign and radix weight
                // as its transpose. Double one factor before multiplying:
                // its magnitude stays below 2^125.
                let mut j = if K == 2 { i } else { 0 };
                while j < y.used {
                    let weight = if K == 2 && i != j { 2 } else { 1 };
                    term(
                        &mut out,
                        x.digits[i],
                        y.digits[j] * weight,
                        18 * (x.positions[i] + y.positions[j]),
                        true,
                    );
                    j += 1;
                }
                i += 1;
            }
            if !out.advance() {
                break;
            }
        }
        Ok(Moment::new(&out, self.len, d, self.ex + self.ey))
    }
}

/// Expose identical state management for paired and unpaired statistics.
macro_rules! accumulator {
    ($(#[$doc:meta])* $t:ident,$k:literal) => {
        $(#[$doc])*
        #[derive(Clone,Debug)]
        pub struct $t<T:DecimalMoments+Copy,const N:usize=16> {
            /// Accumulated observations.
            state:State<N,$k>,
            /// The input format selects decoding and final rounding.
            format:PhantomData<T>,
        }
        impl<T:DecimalMoments+Copy,const N:usize> Default for $t<T,N>{
            fn default()->Self{Self::new()}
        }
        impl<T:DecimalMoments+Copy,const N:usize> $t<T,N>{
            /// Empty, allocation-free state with N sparse positions per column.
            pub const fn new()->Self{Self{state:State::EMPTY,format:PhantomData}}
            /// Count of all accepted observations including zeros.
            pub const fn len(&self)->u64{self.state.len}
            /// Whether the observation count is zero.
            pub const fn is_empty(&self)->bool{self.len()==0}
            /// Combine two partial results before centering or rounding.
            ///
            /// # Errors
            ///
            /// Rejects count overflow or insufficient destination capacity
            /// without changing either accumulator.
            pub const fn merge<const M:usize>(&mut self,other:&$t<T,M>)->Result<(),ConversionError>{
                self.state.merge(&other.state)
            }
        }
    };
}

accumulator!(
    /// Mergeable variance and standard deviation for all bounded decimal types.
    /// N is the number of distinct base-10^18 positions per sum, including
    /// positions that later cancel. The default covers every fixed-scale
    /// input and its square. For widely separated runtime exponents choose
    /// a larger N or use slice reductions. No operation allocates.
    ///
    /// ```
    /// use decimal::{ExactVariance, Fixed64, Population};
    /// type T = Fixed64<2>;
    /// let mut state = ExactVariance::<T>::new();
    /// state.push(T::from_raw(100))?;
    /// state.push(T::from_raw(104))?;
    /// assert_eq!(state.std_dev_exact(Population::Entire)?.raw(), 2);
    /// # Ok::<(),decimal::ConversionError>(())
    /// ```
    ExactVariance,2
);
accumulator!(
    /// Mergeable covariance of finite pairs for all bounded decimal types.
    /// Stores two exact sums and one exact dot product. Each column has
    /// N sparse positions, with the same capacity policy as [ExactVariance].
    ExactCovariance,3
);

/// All finishes borrow the state and round only the final result.
macro_rules! finish {
    ($ty:ty,$name:ident,$round:ident,$exact:ident,$projection:ident,$doc:literal) => {
        #[doc=concat!($doc," with explicit rounding and final flags.")]
        ///
        /// # Errors
        ///
        /// Rejects insufficient observations and fixed-point overflow.
        pub const fn $round(&self, p: Population, mode: Rounding) -> Rounded<$ty> {
            match self.state.finish(p) {
                Ok(m) => <$ty>::finish_reduction(m.$projection(), mode),
                Err(e) => Err(e),
            }
        }
        #[doc=concat!($doc," with ties to even.")]
        ///
        /// # Errors
        ///
        /// Rejects insufficient observations and fixed-point overflow.
        pub const fn $name(&self, p: Population) -> Result<$ty, ConversionError> {
            match self.$round(p, Rounding::HalfEven) {
                Ok((x, _)) => Ok(x),
                Err(e) => Err(e),
            }
        }
        #[doc=concat!($doc," requiring exact representation.")]
        ///
        /// # Errors
        ///
        /// Also rejects an inexact result.
        pub const fn $exact(&self, p: Population) -> Result<$ty, ConversionError> {
            exact!(self.$round(p, Rounding::HalfEven))
        }
    };
}

/// Decode only the new row. Never round intermediate sums or products.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl<const N:usize,$($(const $s:i16),+)?> ExactVariance<crate::$t$(<$($s),+>)?,N> $(where ():crate::NumericPrecision<$prec>)? {
            /// Append one finite observation.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite input, count overflow or capacity exhaustion without mutation.
            pub const fn push(&mut self,x:crate::$t$(<$($s),+>)?)->Result<(),ConversionError>{
                let Some(v)=x.finite_value() else {return Err(ConversionError::NonFinite)};
                self.state.push(v,v)
            }
            finish!(crate::$t$(<$($s),+>)?,variance,variance_round,variance_exact,value,"Variance");
            finish!(crate::$t$(<$($s),+>)?,std_dev,std_dev_round,std_dev_exact,std_dev,"Standard deviation");
        }
        impl<const N:usize,$($(const $s:i16),+)?> ExactCovariance<crate::$t$(<$($s),+>)?,N> $(where ():crate::NumericPrecision<$prec>)? {
            /// Append a finite pair.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, count overflow or capacity exhaustion without mutation.
            pub const fn push(&mut self,x:crate::$t$(<$($s),+>)?,y:crate::$t$(<$($s),+>)?)->Result<(),ConversionError>{
                let (Some(a),Some(b))=(x.finite_value(),y.finite_value()) else {return Err(ConversionError::NonFinite)};
                self.state.push(a,b)
            }
            finish!(crate::$t$(<$($s),+>)?,covariance,covariance_round,covariance_exact,value,"Covariance");
        }
    };
}
crate::traits::decompose::formats!(bounded);
