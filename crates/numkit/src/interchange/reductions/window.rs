//! Adaptive decimal96, decimal128 and decimal256 bins. Indices are relative to the same exponent
//! origin as the full array, so independent chunks can grow in either
//! direction and still merge without rescaling.

use alloc::vec::Vec;

use super::{Bins, ConversionError};

/// Room for a full product, carries, low rounding bins and nearby terms.
const INLINE: usize = 24;

/// Upper limit on the number of occupied bins per aligned term, including
/// twenty extra digits for the total count and up to seventeen for alignment.
const TERM: usize = (140_usize + 20 + 17).div_ceil(18);

/// A contiguous subrange of the N-bin layout. An empty vector selects
/// the small array. The first term positions it anywhere in the layout.
#[derive(Clone, Debug)]
pub struct Window<const N: usize> {
    /// Absolute index of the first stored bin. N denotes an empty window.
    start: usize,
    /// Absolute range requested by insertions and merges, excluding
    /// spare capacity. Merging nearby ranges can stay entirely inline.
    used: core::ops::Range<usize>,
    /// Storage before the first spill.
    local: [i64; INLINE],
    /// Expanded storage, never constructed as a large temporary array.
    heap: Vec<i64>,
}

impl<const N: usize> super::State<Window<N>> {
    /// The first stored bin is relative to the full layout. Its weight
    /// must travel with the slice, even when only inline bins are used.
    pub(super) const fn mean_bins(&self) -> (&[i64], i64) {
        (self.bins.words(), 18 * self.bins.start as i64)
    }
}

impl<const N: usize> AsRef<[i64]> for Window<N> {
    fn as_ref(&self) -> &[i64] {
        self.words()
    }
}

impl<const N: usize> Window<N> {
    /// Borrow the same storage for const means and runtime reductions.
    const fn words(&self) -> &[i64] {
        if self.start == N {
            &[]
        } else if self.heap.is_empty() {
            &self.local
        } else {
            self.heap.as_slice()
        }
    }
}
impl<const N: usize> AsMut<[i64]> for Window<N> {
    fn as_mut(&mut self) -> &mut [i64] {
        if self.start == N {
            &mut []
        } else if self.heap.is_empty() {
            &mut self.local
        } else {
            &mut self.heap
        }
    }
}

impl<const N: usize> super::Owned for Window<N> {
    const EMPTY: Self = Self {
        start: N,
        used: N..N,
        local: [0; INLINE],
        heap: Vec::new(),
    };
}

impl<const N: usize> Bins for Window<N> {
    fn first(&self) -> usize {
        self.start
    }

    fn source(&self) -> (usize, &[i64]) {
        let range = self.used.start - self.start..self.used.end - self.start;
        match self.as_ref().get(range) {
            Some(active) => (self.used.start, active),
            None => (self.start, self.as_ref()),
        }
    }

    fn prepare(&mut self, index: usize) -> Result<(), ConversionError> {
        // Retain five zero bins below every term. Even if a more precise
        // zero fixes the preferred quantum, finish sees the same six
        // leading bins as in the dense representation.
        self.cover(index.saturating_sub(5), (index + TERM).min(N))
    }

    fn cover(&mut self, first: usize, end: usize) -> Result<(), ConversionError> {
        if first == end {
            return Ok(());
        }
        let old_len = self.as_ref().len();
        let old_end = self.start + old_len;
        let used = if old_len == 0 {
            first..end
        } else {
            first.min(self.used.start)..end.max(self.used.end)
        };
        if first >= self.start && end <= old_end {
            self.used = used;
            return Ok(());
        }
        let left = self.start.min(first);
        let right = if old_len == 0 { end } else { old_end.max(end) };
        // Geometric growth amortizes a run of successively wider inputs.
        // Center the union where possible, clipping at the format limits.
        let len = (right - left).max(2 * old_len).max(INLINE).min(N);
        let start = left.saturating_sub((len - (right - left)) / 2).min(N - len);
        if len > INLINE {
            let mut bins = Vec::new();
            bins.try_reserve_exact(len)
                .map_err(|_| ConversionError::Range)?;
            bins.resize(len, 0);
            if old_len != 0 {
                let dest = bins
                    .get_mut(self.start - start..old_end - start)
                    .ok_or(ConversionError::Range)?;
                dest.copy_from_slice(self.as_ref());
            }
            self.heap = bins;
        }
        self.used = used;
        self.start = start;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::Window;
    use crate::{
        Rounding,
        bounded::{Value, Wide, ten},
        interchange::reductions::State,
    };

    /// Check that physical placement never changes magnitude, sign,
    /// quantum or the sticky tail. Use a small dense layout as the oracle.
    #[test]
    fn dense_equivalence() {
        type Adaptive = Window<512>;
        let mut seed = 19u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let max = ten(140) - Wide::ONE;
        for _ in 0..64 {
            let mut sum = State::<Adaptive>::EMPTY;
            let mut dense = State::<[i64; 512]>::EMPTY;
            for _ in 0..8 {
                let mut chunk = State::<Adaptive>::EMPTY;
                let mut reference = State::<[i64; 512]>::EMPTY;
                for _ in 0..(next() % 10) {
                    let e = (next() % 9000) as i64;
                    let m = match next() % 4 {
                        0 => Wide::ZERO,
                        1 => max,
                        _ => Wide::from(next()),
                    };
                    let term = Value::new(next() % 2 == 0, m, e);
                    chunk.insert(term, 0).unwrap();
                    reference.insert(term, 0).unwrap();
                }
                if next() % 2 == 0 {
                    core::mem::swap(&mut sum, &mut chunk);
                    core::mem::swap(&mut dense, &mut reference);
                }
                sum.merge(&chunk).unwrap();
                dense.merge(&reference).unwrap();
                let a = sum.finish(0, Rounding::Floor);
                let b = dense.finish(0, Rounding::Floor);
                assert_eq!((a.neg, a.m, a.e, a.tail), (b.neg, b.m, b.e, b.tail));
            }
        }
    }
}
