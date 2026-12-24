//! Finite sums and dot products in signed base 10^18. Each bin stays
//! strictly between -RADIX and RADIX. Opposite signs can cancel across
//! arbitrary exponent gaps, even after merging independently built chunks.

#![expect(
    clippy::indexing_slicing,
    reason = "limb counts stay below eight and shifts below eighteen"
)]

use core::fmt::Debug;

use hybrid_array::Array;

use self::sealed::{Bins, Layout, Owned};
#[cfg(feature = "alloc")]
use crate::{Bid256, Dpd256};
mod borrowed;
pub use borrowed::{BorrowedDot, BorrowedSum};
#[cfg(feature = "alloc")]
mod window;
#[cfg(feature = "alloc")]
use self::window::Window as AdaptiveBins;
#[cfg(not(feature = "alloc"))]
/// Allocator-free builds retain full inline capacity.
type AdaptiveBins<const N: usize> = [i64; N];
use crate::{
    Bid32, Bid64, Bid96, Bid128, ConversionError, Dpd32, Dpd64, Dpd96, Dpd128, Fixed32, Fixed64,
    Fixed96, Fixed128, Fixed256, Numeric, Rounding, Status,
    bounded::{Value, Wide},
};

/// Eighteen digits leave room for two signed digits plus a carry.
const RADIX: i64 = 1_000_000_000_000_000_000;

/// Move a carry to the next bin. The remainder can have either sign.
const fn accumulate(slot: &mut i64, add: i64) -> i64 {
    let v = *slot + add;
    if v >= RADIX {
        *slot = v - RADIX;
        1
    } else if v <= -RADIX {
        *slot = v + RADIX;
        -1
    } else {
        *slot = v;
        0
    }
}

/// Internal shape of the two workspaces for a single input format.
mod sealed {
    use super::{ConversionError, Debug};

    /// Logical indices refer to the complete format, even when only
    /// part of the exponent range is materialized.
    pub trait Bins: AsRef<[i64]> + AsMut<[i64]> + Debug {
        /// Logical index of the first stored bin.
        fn first(&self) -> usize {
            0
        }
        /// Occupied range with carry and rounding headroom, excluding spare capacity.
        fn source(&self) -> (usize, &[i64]) {
            (self.first(), self.as_ref())
        }
        /// Make room for a term starting at index and its carries.
        fn prepare(&mut self, _index: usize) -> Result<(), ConversionError> {
            Ok(())
        }
        /// Include the other accumulator's half-open range before merging.
        fn cover(&mut self, _first: usize, _end: usize) -> Result<(), ConversionError> {
            Ok(())
        }
    }

    /// Owned bins support creating an empty value and cloning independently.
    pub trait Owned: Bins + Clone {
        /// Construct without allocating, including in const contexts.
        const EMPTY: Self;
    }

    impl<const N: usize> Bins for [i64; N] {}
    impl<const N: usize> Owned for [i64; N] {
        const EMPTY: Self = [0; N];
    }

    /// Bins are sized by exponent range, precision and the count bound.
    pub trait Layout {
        /// Storage for sums.
        type Sum: Owned;
        /// Storage for exact products.
        type Dot: Owned;
        /// Smallest exponent of one input.
        const LOW: i64;
    }
}

impl<N: crate::fixed::BinCount> Bins for Array<i64, N> {}
impl<N: crate::fixed::BinCount> Owned for Array<i64, N> {
    const EMPTY: Self = N::EMPTY;
}

/// A fixed-scale or IEEE type with bounded exact accumulation storage.
pub trait Accumulate: Layout {}
impl<T: Layout> Accumulate for T {}

/// Signed bins, term count and preferred quantum. The sign mask records
/// even zero inputs so signed zero is independent of the order of merging.
#[derive(Debug)]
struct State<B> {
    /// Least significant bin first.
    bins: B,
    /// Count including signed zeros.
    len: u64,
    /// Smallest supplied exponent, zero before the first term.
    quantum: i64,
    /// Bit zero for positive terms, bit one for negative terms.
    signs: u8,
}

/// Copy straight into the destination, even in unoptimized builds.
impl<B: Owned> Clone for State<B> {
    fn clone(&self) -> Self {
        let mut z = Self::EMPTY;
        z.clone_from(self);
        z
    }

    fn clone_from(&mut self, other: &Self) {
        self.bins.clone_from(&other.bins);
        self.len = other.len;
        self.quantum = other.quantum;
        self.signs = other.signs;
    }
}

impl<const N: usize> State<[i64; N]> {
    /// Dense storage starts at the format's minimum exponent.
    const fn mean_bins(&self) -> (&[i64], i64) {
        (&self.bins, 0)
    }
}

impl<B: Owned> State<B> {
    /// An empty state. The dense layout is entirely zero, so a constructor
    /// can clear its destination without building the bins elsewhere.
    const EMPTY: Self = Self {
        bins: B::EMPTY,
        len: 0,
        quantum: 0,
        signs: 0,
    };
}

impl<B: Bins> State<B> {
    /// The first exponent has no predecessor to compare with.
    fn lower(&self, e: i64) -> i64 {
        if self.len == 0 {
            e
        } else {
            self.quantum.min(e)
        }
    }

    /// Align a complete finite coefficient and propagate only live carries.
    fn insert(&mut self, x: Value, low: i64) -> Result<(), ConversionError> {
        let len = self.len.checked_add(1).ok_or(ConversionError::Range)?;
        let offset = (x.e - low) as usize;
        if !x.m.is_zero() {
            self.bins.prepare(offset / 18)?;
        }
        self.quantum = self.lower(x.e);
        self.len = len;
        self.signs |= if x.neg { 2 } else { 1 };
        if x.m.is_zero() {
            return Ok(());
        }
        // A decimal256 product can need 157 digits after alignment.
        // Split off the low bin before multiplying the shorter prefix.
        let shift = offset % 18;
        let index = offset / 18 - self.bins.first();
        let slots = self.bins.as_mut().iter_mut().skip(index);
        let mut limbs = x.m.into_limbs();
        let mut len = 8;
        while len > 0 && limbs[len - 1] == 0 {
            len -= 1;
        }
        if len == 1 {
            // Two blocks cover any single-word coefficient.
            let cut = crate::limbs::TEN[18 - shift];
            let (high, low) = (limbs[0] / cut, limbs[0] % cut);
            let low = (low * crate::limbs::TEN[shift]) as i64;
            let (top, mid) = (high / RADIX as u64, (high % RADIX as u64) as i64);
            let mut carry = 0;
            for (i, slot) in slots.enumerate() {
                let digit = match i {
                    0 => low,
                    1 => mid,
                    2 => top as i64,
                    _ => 0,
                };
                carry = accumulate(slot, carry + if x.neg { -digit } else { digit });
                if i >= 1 && carry == 0 && (i > 1 || top == 0) {
                    break;
                }
            }
            return Ok(());
        }
        // Digits of the coefficient times 10^shift, one block at a time.
        let scale = crate::limbs::TEN[shift] as u128;
        let (mut high, mut carry) = (0u128, 0);
        for slot in slots {
            let block = if len == 0 {
                high
            } else {
                let r = crate::limbs::cut18(&mut limbs, len);
                while len > 0 && limbs[len - 1] == 0 {
                    len -= 1;
                }
                r as u128 * scale + high
            };
            high = block / RADIX as u128;
            let digit = (block % RADIX as u128) as i64;
            carry = accumulate(slot, carry + if x.neg { -digit } else { digit });
            if len == 0 && high == 0 && carry == 0 {
                break;
            }
        }
        Ok(())
    }

    /// Combine equal layouts. A count overflow leaves both states intact.
    fn merge<C: Bins>(&mut self, other: &State<C>) -> Result<(), ConversionError> {
        let len = self
            .len
            .checked_add(other.len)
            .ok_or(ConversionError::Range)?;
        let (first, rhs) = other.bins.source();
        self.bins.cover(first, first + rhs.len())?;
        if other.len != 0 {
            self.quantum = self.lower(other.quantum);
        }
        self.len = len;
        self.signs |= other.signs;
        if rhs.is_empty() {
            return Ok(());
        }
        let skip = first - self.bins.first();
        let mut slots = self.bins.as_mut().iter_mut().skip(skip);
        let mut carry = 0;
        for (digit, slot) in rhs.iter().zip(slots.by_ref()) {
            carry = accumulate(slot, *digit + carry);
        }
        // The source can end before the destination. Propagate any
        // remaining carry beyond the last source bin.
        for slot in slots {
            if carry == 0 {
                break;
            }
            carry = accumulate(slot, carry);
        }
        debug_assert_eq!(carry, 0);
        Ok(())
    }

    /// Read signed digits as a magnitude without touching the bins, since
    /// a dense decimal256 state is too large to copy. Keep six leading bins
    /// (at least 91 digits when a bin is discarded) and a sticky bit.
    /// Every destination needs at most 77 digits plus a guard digit.
    fn finish(&self, low: i64, mode: Rounding) -> Value {
        let low = low + 18 * self.bins.first() as i64;
        let mut rest = self.bins.as_ref();
        while let [lower @ .., 0] = rest {
            rest = lower;
        }
        let Some(high) = rest.last() else {
            let neg = self.signs == 2 || (self.signs == 3 && mode == Rounding::Floor);
            return Value::new(neg, Wide::ZERO, self.quantum);
        };
        let neg = *high < 0;
        let mut m = Wide::ZERO;
        let mut kept = 0;
        // The digits below v have the sign of their leading nonzero bin.
        // If it opposes the total, v lends one unit to the next digit.
        let mut lent = 0;
        let mut tail = true;
        while kept < 6
            && let [lower @ .., v] = rest
        {
            let next = if tail {
                lower.iter().rev().find(|v| **v != 0)
            } else {
                None
            };
            tail = next.is_some();
            let borrow = i64::from(next.is_some_and(|v| (*v < 0) != neg));
            let digit = (if neg { -*v } else { *v }) + lent * RADIX - borrow;
            lent = borrow;
            // Cancellation can clear leading digits.
            if kept > 0 || digit != 0 {
                m = m * Wide::from(RADIX as u64) + Wide::from(digit as u64);
                kept += 1;
            }
            rest = lower;
        }
        let e = low + 18 * rest.len() as i64;
        let mut z = Value { m, e, neg, tail };
        if e < self.quantum {
            z.strip(self.quantum - e);
        }
        z
    }
}

/// Declare the common lifecycle while keeping sums and products distinct.
macro_rules! accumulator {
    ($(#[$doc:meta])* $name:ident, $layout:ident) => {
        $(#[$doc])*
        #[derive(Debug)]
        pub struct $name<T: Accumulate>(State<T::$layout>);
        impl<T: Accumulate> Clone for $name<T> {
            fn clone(&self) -> Self {
                let mut z = Self::EMPTY;
                z.clone_from(self);
                z
            }

            fn clone_from(&mut self, other: &Self) {
                self.0.clone_from(&other.0);
            }
        }
        impl<T: Accumulate> Default for $name<T> {
            fn default() -> Self { Self::new() }
        }
        impl<T: Accumulate> $name<T> {
            /// Start an empty accumulator without allocating.
            pub const fn new() -> Self { Self::EMPTY }
            /// Avoid intermediate copies of the bins in unoptimized builds.
            const EMPTY: Self = Self(State::EMPTY);
            /// Number of accepted inputs, including zeros.
            pub const fn len(&self) -> u64 { self.0.len }
            /// Whether the next input would be the first.
            pub const fn is_empty(&self) -> bool { self.len() == 0 }
            /// Merge exact partial results without rounding.
            ///
            /// # Errors
            ///
            /// Rejects count overflow or a failed storage reservation before changing the accumulator.
            pub fn merge(&mut self, other: &Self) -> Result<(), ConversionError> {
                self.0.merge(&other.0)
            }
        }
    };
}

accumulator!(
    /// Exact sum of up to `u64::MAX` finite terms. Round once at the end.
    /// The empty IEEE sum is +0. Cancellation gives -0 under Floor.
    /// A sum of only negative zeros preserves that sign in every mode.
    ///
    /// With `alloc`, decimal96 and decimal128 use the same storage policy
    /// as decimal256. It keeps nearby exponents inline and grows a
    /// heap buffer for wider spans. For decimal256 without `alloc`,
    /// use [BorrowedSum] for full capacity or [crate::SparseSum] for bounded storage.
    ///
    /// ```
    /// use decimal::{Bid64, ExactSum, Rounding};
    /// let mut sum = ExactSum::<Bid64>::new();
    /// for term in ["1e16", "1", "-1e16"] {
    ///     sum.push(term.parse()?)?;
    /// }
    /// assert_eq!(sum.finish_round(Rounding::HalfEven).0, Bid64::ONE);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    ExactSum, Sum
);
accumulator!(
    /// Exact sum of finite products. Neither products nor partial sums
    /// are rounded. With `alloc`, decimal96 and decimal128 use the same
    /// adaptive storage as decimal256, which grows from a small inline buffer
    /// onto the heap as the exponent span increases. For decimal256 without `alloc`,
    /// use [BorrowedDot] for full capacity or [crate::SparseDot] for bounded storage.
    /// Other formats always use inline storage.
    ExactDot, Dot
);

/// Choose capacity for the entire exponent span and 20 extra count digits.
macro_rules! layout {
    (@bins ($n:ident<$p:ident>)) => { Array<i64, <() as crate::NumericPrecision<$p>>::$n> };
    (@bins $n:expr) => { [i64; $n] };
    (@bins $n:expr, $storage:ident) => { $storage<$n> };
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $n:tt,$m:tt,$lo:expr $(,$storage:ident)?) => {
        impl$(<$(const $s: i16),+>)? Layout for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            type Sum = layout!(@bins $n $(,$storage)?);
            type Dot = layout!(@bins $m $(,$storage)?);
            const LOW: i64 = $lo;
        }
    };
}

impl super::Decoded {
    /// Exact compact product for the accumulator.
    const fn product(self, b: Self) -> Value {
        Value::product(self, b)
    }
}
/// Use the native IEEE final rounding and status kernel for each encoding.
macro_rules! ieee {
    ($t:ident,$n:literal,$m:literal $(,$storage:ident)?) => {
        layout!($t, $n, $m, $t::FORMAT.etiny() $(,$storage)?);
        impl ExactSum<$t> {
            /// Divide the exact sum by its count and round only the result.
            ///
            /// # Errors
            ///
            /// An empty accumulator has no mean.
            pub const fn mean_round(
                &self,
                mode: Rounding,
            ) -> Result<($t, Status), ConversionError> {
                if self.0.len == 0 {
                    return Err(ConversionError::Invalid);
                }
                let (words, offset) = self.0.mean_bins();
                let v = crate::reduction::stream_mean(
                    words,
                    self.0.len,
                    $t::LOW + offset,
                    self.0.quantum,
                    self.0.signs,
                    mode,
                );
                $t::finish_reduction(v, mode)
            }

            /// Accumulate a finite term.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite values, count overflow or a failed storage reservation without mutation.
            pub fn push(&mut self, x: $t) -> Result<(), ConversionError> {
                if !x.is_finite() {
                    return Err(ConversionError::NonFinite);
                }
                self.0.insert(x.fields().wide(), $t::LOW)
            }
            /// Round the exact sum to the input format and report final flags.
            pub fn finish_round(&self, mode: Rounding) -> ($t, Status) {
                $t::result($t::FORMAT.round(self.0.finish($t::LOW, mode), mode))
            }
        }
        impl ExactDot<$t> {
            /// Accumulate the unrounded product of two finite inputs.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite values, count overflow or a failed storage reservation without mutation.
            pub fn add_product(&mut self, a: $t, b: $t) -> Result<(), ConversionError> {
                if !a.is_finite() || !b.is_finite() {
                    return Err(ConversionError::NonFinite);
                }
                self.0.insert(a.fields().product(b.fields()), 2 * $t::LOW)
            }
            /// Round the exact dot product and report final flags.
            pub fn finish_round(&self, mode: Rounding) -> ($t, Status) {
                $t::result($t::FORMAT.round(self.0.finish(2 * $t::LOW, mode), mode))
            }
        }
    };
}
ieee!(Bid32, 13, 24);
ieee!(Dpd32, 13, 24);
ieee!(Bid64, 45, 89);
ieee!(Dpd64, 45, 89);
ieee!(Bid96, 175, 347, AdaptiveBins);
ieee!(Bid128, 686, 1371, AdaptiveBins);
#[cfg(feature = "alloc")]
ieee!(Bid256, 174768, 349535, AdaptiveBins);
ieee!(Dpd96, 175, 347, AdaptiveBins);
ieee!(Dpd128, 686, 1371, AdaptiveBins);
#[cfg(feature = "alloc")]
ieee!(Dpd256, 174768, 349535, AdaptiveBins);

/// Fixed-point products always share the exponent -2S.
macro_rules! fixed {
    ($t:ident $(<$p:ident>)?, $n:tt, $m:tt $(,$expand:ident)?) => {
        layout!($t<$($p,)?S> $(where $p)?,$n,$m,-(S as i64));
        impl<$(const $p:i16,)? const S:i16> ExactSum<$t<$($p,)?S>> $(where (): crate::NumericPrecision<$p>)? {
            /// Divide the exact sum by its count and round only the result.
            ///
            /// # Errors
            ///
            /// An empty accumulator has no mean.
            pub const fn mean_round(&self,mode:Rounding)->Result<($t<$($p,)?S>, Status), ConversionError>{
                if self.0.len==0 {return Err(ConversionError::Invalid);}
                let v=crate::reduction::stream_mean(self.0.bins.as_slice(),self.0.len,<$t<$($p,)?S>>::LOW,
                   self.0.quantum,self.0.signs,mode);
                <$t<$($p,)?S>>::finish_reduction(v,mode)
            }

            /// Accumulate a term without narrowing.
            ///
            /// # Errors
            ///
            /// Rejects count overflow.
            pub fn push(&mut self, x: $t<$($p,)?S>) -> Result<(), ConversionError> {
                self.0.insert(x.fields()$(.$expand())?, $t::<$($p,)?S>::LOW)
            }
            /// Return the exact sum in the original type.
            ///
            /// # Errors
            ///
            /// Rejects an out-of-range final coefficient.
            pub fn finish(&self) -> Result<$t<$($p,)?S>, ConversionError> {
                $t::fit(self.0.finish($t::<$($p,)?S>::LOW, Rounding::HalfEven), None)
            }
        }
        impl<$(const $p:i16,)? const S:i16> ExactDot<$t<$($p,)?S>> $(where (): crate::NumericPrecision<$p>)? {
            /// Accumulate a product without intermediate rounding.
            ///
            /// # Errors
            ///
            /// Rejects count overflow.
            pub fn add_product(&mut self, a: $t<$($p,)?S>, b: $t<$($p,)?S>) -> Result<(), ConversionError> {
                let a = a.fields()$(.$expand())?;
                let b = b.fields()$(.$expand())?;
                self.0.insert(Value::new(a.neg ^ b.neg, a.m * b.m, a.e + b.e), 2 * $t::<$($p,)?S>::LOW)
            }
            /// Choose the output scale and round the entire dot product once.
            ///
            /// # Errors
            ///
            /// Rejects overflow after rounding.
            pub fn finish_round<const OUT: i16>(&self, mode: Rounding) -> Result<$t<$($p,)?OUT>, ConversionError> {
                $t::fit(self.0.finish(2 * $t::<$($p,)?S>::LOW, mode), Some(mode))
            }
        }
    };
}
fixed!(Fixed32, 2, 3, wide);
fixed!(Fixed64, 3, 4, wide);
fixed!(Fixed96, 3, 5, wide);
fixed!(Fixed128, 4, 6, wide);
fixed!(Fixed256, 6, 10);
fixed!(Numeric<P>, (SumBins<P>), (DotBins<P>));

#[cfg(test)]
mod tests {
    use super::{RADIX, State, Value, Wide};
    use crate::Rounding;

    /// Normalize every digit from the least significant bin upwards.
    fn reference<const N: usize>(state: &State<[i64; N]>, mode: Rounding) -> Value {
        let mut bins = state.bins;
        let Some(high) = bins.iter().rev().find(|v| **v != 0) else {
            let neg = state.signs == 2 || (state.signs == 3 && mode == Rounding::Floor);
            return Value::new(neg, Wide::ZERO, state.quantum);
        };
        let neg = *high < 0;
        let mut borrow = 0;
        for slot in &mut bins {
            let v = (if neg { -*slot } else { *slot }) - borrow;
            borrow = i64::from(v < 0);
            *slot = v + borrow * RADIX;
        }
        assert_eq!(borrow, 0);
        let mut digits = bins.iter().rev().skip_while(|v| **v == 0);
        let mut m = Wide::ZERO;
        for v in digits.by_ref().take(6) {
            m = m * Wide::from(RADIX as u64) + Wide::from(*v as u64);
        }
        let e = 18 * digits.clone().count() as i64;
        let tail = digits.any(|v| *v != 0);
        let mut z = Value { m, e, neg, tail };
        if e < state.quantum {
            z.strip(state.quantum - e);
        }
        z
    }

    /// Every coefficient width and offset within a bin, with cancellation.
    /// Compare the bins with separate sums of both signs.
    #[test]
    fn inserted_terms_add_up() {
        type Total = ruint::Uint<1024, 16>;
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let radix = Total::from(RADIX as u64);
        for _ in 0..if cfg!(debug_assertions) { 500 } else { 20_000 } {
            let mut state = State::<[i64; 16]>::EMPTY;
            let mut sums = [Total::ZERO; 2];
            let mut last = Value::new(false, Wide::ZERO, 0);
            for _ in 0..1 + next() % 12 {
                let mut m = Wide::from_limbs(core::array::from_fn(|_| match next() % 4 {
                    0 => u64::MAX,
                    1 => 0,
                    _ => next(),
                }));
                // Leave from none to all 512 bits.
                m >>= (next() % 513) as usize;
                let mut x = Value::new(next() % 2 == 0, m, (next() % 100) as i64);
                if next() % 4 == 0 {
                    // Cancel the previous term.
                    x = Value::new(!last.neg, last.m, last.e);
                }
                last = Value::new(x.neg, x.m, x.e);
                sums[usize::from(x.neg)] +=
                    Total::from(x.m) * Total::from(10).pow(Total::from(x.e));
                state.insert(x, 0).unwrap();
            }
            let [mut plus, mut minus] = sums;
            let mut unit = Total::from(1);
            for v in state.bins {
                assert!(v.abs() < RADIX);
                // Move negative digits to the other side of the equation.
                let side = if v < 0 { &mut plus } else { &mut minus };
                *side += Total::from(v.unsigned_abs()) * unit;
                unit = unit.wrapping_mul(radix);
            }
            assert_eq!(plus, minus, "{:?}", state.bins);
        }
    }

    /// Mix long zero runs with bins next to the radix. Leading digits then
    /// cancel in chains and borrows cross many empty bins.
    #[test]
    fn borrowed_digits() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for round in 0..20_000 {
            let mut state = State::<[i64; 14]>::EMPTY;
            let zeros = next() % 8;
            for slot in &mut state.bins {
                let v = match next() % 8 {
                    n if n < zeros => 0,
                    0 | 1 => 1,
                    2 | 3 => RADIX - 1,
                    4 => RADIX - 2,
                    _ => (next() % RADIX as u64) as i64,
                };
                *slot = if next() % 2 == 0 { v } else { -v };
            }
            state.signs = (next() % 4) as u8;
            state.len = 1;
            // The quantum never exceeds the exponent of a nonzero digit.
            let low = state.bins.iter().position(|v| *v != 0).unwrap_or(0) as u64;
            state.quantum = (next() % (18 * low + 1)) as i64;
            for mode in [Rounding::HalfEven, Rounding::Floor] {
                let a = state.finish(0, mode);
                let b = reference(&state, mode);
                assert_eq!(
                    (a.neg, a.m, a.e, a.tail),
                    (b.neg, b.m, b.e, b.tail),
                    "{round} {:?}",
                    state.bins
                );
            }
        }
    }
}

/// Verify the production carry step over every in-range pair of signed
/// bins and an arbitrary carry from the preceding bin.
#[cfg(kani)]
#[kani::proof]
fn reduction_signed_bin() {
    let (a, b, cin): (i64, i64, i64) = kani::any();
    kani::assume(-RADIX < a && a < RADIX);
    kani::assume(-RADIX < b && b < RADIX);
    kani::assume(-1 <= cin && cin <= 1);
    let mut slot = a;
    let carry = accumulate(&mut slot, b + cin);
    assert!(-1 <= carry && carry <= 1);
    assert!(-RADIX < slot && slot < RADIX);
    assert_eq!(slot + RADIX * carry, a + b + cin);
}
