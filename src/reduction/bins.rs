//! Replay a slice in windows of signed base-10^18 digits. Exponent gaps
//! between windows consume constant space and bounded work.

use crate::{
    Rounding,
    bounded::{Value, Wide, div_small, scale_256},
    traits::{inspect::zeros, integer::extend},
};

/// Same radix as the streaming ExactSum and ExactDot accumulators.
const BASE: i128 = 1_000_000_000_000_000_000;
/// Fourteen bins leave at least ten full bins after two u64 divisions.
const KEEP: usize = 14;
/// Number of consecutive bins accumulated in one pass.
const WINDOW: usize = 32;

/// Leading magnitude in descending order, with an exact discarded-nonzero bit.
#[derive(Clone, Copy)]
pub(super) struct Head {
    /// Most significant bin first, padded with zeros on the right.
    pub(super) words: [u64; KEEP],
    /// Power of BASE of the first word.
    pub(super) high: i64,
    /// Some lower bin was nonzero.
    pub(super) tail: bool,
}

impl Head {
    /// Start with no digits.
    const EMPTY: Self = Self {
        words: [0; KEEP],
        high: 0,
        tail: false,
    };

    /// Insert a more significant digit. Skip zero runs without losing their scale.
    #[expect(clippy::indexing_slicing, reason = "both loops are bounded by KEEP")]
    const fn put(&mut self, digit: u64, index: i64) {
        if digit == 0 {
            return;
        }
        if self.words[0] != 0 {
            let gap = index - self.high;
            let n = if gap >= KEEP as i64 {
                KEEP
            } else {
                gap as usize
            };
            let mut i = KEEP;
            while i > 0 {
                i -= 1;
                if i >= KEEP - n {
                    self.tail |= self.words[i] != 0;
                }
                self.words[i] = if i >= n { self.words[i - n] } else { 0 };
            }
        }
        self.words[0] = digit;
        self.high = index;
    }

    /// Divide the prefix before rounding. The unseen fraction is below one
    /// unit, so it cannot carry across a nonzero integer divisor.
    #[expect(
        clippy::indexing_slicing,
        reason = "indices are in the retained prefix"
    )]
    pub(super) const fn divide(self, count: u64) -> Self {
        if count == 1 || self.words[0] == 0 {
            return self;
        }
        let mut out = Self::EMPTY;
        let mut r = 0;
        let mut i = 0;
        let mut start = KEEP;
        while i < KEEP {
            let x = r * BASE as u128 + self.words[i] as u128;
            let q = (x / count as u128) as u64;
            r = x % count as u128;
            if q != 0 && start == KEEP {
                start = i;
                out.high = self.high - i as i64;
            }
            if i >= start {
                out.words[i - start] = q;
            }
            i += 1;
        }
        out.tail = self.tail || r != 0;
        out
    }

    /// Six bins leave at least 91 significant digits. Every bounded
    /// destination needs at most 77 plus a guard and a sticky bit.
    #[expect(clippy::indexing_slicing, reason = "loop covers exactly KEEP bins")]
    pub(super) const fn value(self, neg: bool, preferred: i64) -> Value {
        if self.words[0] == 0 {
            return Value::new(neg, Wide::ZERO, preferred);
        }
        let mut m = Wide::ZERO;
        let mut tail = self.tail;
        let mut i = 0;
        while i < KEEP {
            if i < 6 {
                m = scale_256(m, 18).wrapping_add(extend(self.words[i] as u128));
            } else {
                tail |= self.words[i] != 0;
            }
            i += 1;
        }
        trim(
            Value {
                m,
                e: 18 * (self.high - 5),
                neg,
                tail,
            },
            preferred,
        )
    }
}

/// Remove only padding introduced by the calculation.
pub(super) const fn trim(mut v: Value, preferred: i64) -> Value {
    if !v.tail && v.e < preferred {
        let z = zeros(v.m) as i64;
        let n = if z < preferred - v.e {
            z
        } else {
            preferred - v.e
        };
        v.m = v.cut(n).0;
        v.e += n;
    }
    v
}

/// Maintain both signs until the highest bin settles the sign of the sum.
/// This avoids losing low digits when high terms cancel.
struct Side {
    /// Most significant nonzero digits of this signed interpretation.
    head: Head,
    /// Signed quotient carried into the next higher place.
    carry: i128,
}

impl Side {
    /// Normalize one bin by Euclidean division, including negative borrows.
    const fn push(&mut self, x: i128, k: i64) {
        let t = x + self.carry;
        self.head.put(t.rem_euclid(BASE) as u64, k);
        self.carry = t.div_euclid(BASE);
    }

    /// A carry settles to zero or -1 in two bins. Skip the middle of a
    /// long run of zeros or nines, retaining a full prefix at the far end.
    const fn gap(&mut self, mut k: i64, end: i64) {
        while k < end && self.carry != 0 {
            self.push(0, k);
            k += 1;
            if self.carry == -1 && end - k > KEEP as i64 {
                self.head.tail = true;
                k = end - KEEP as i64;
            }
        }
    }
}

/// Unnormalized signed digits from one pass over the inputs. Each term
/// contributes less than BASE per bin, even after decimal alignment.
#[derive(Clone, Copy, Debug)]
pub(super) struct Block<const N: usize> {
    /// Raw aligned digits. Even three contributions per slice element,
    /// each below BASE, fit i128 for all supported address widths.
    pub(super) bins: [i128; N],
    /// Exclusive upper bound on live slots.
    pub(super) used: usize,
    /// Lowest bin in this pass.
    pub(super) low: i64,
    /// Next occupied bin beyond this pass.
    pub(super) next: i64,
}

impl<const N: usize> Block<N> {
    /// Start at a power of BASE.
    pub(super) const fn new(low: i64) -> Self {
        Self {
            bins: [0; N],
            used: 0,
            low,
            next: i64::MAX,
        }
    }

    /// Align after splitting into limbs so even a 154-digit product fits.
    #[expect(
        clippy::indexing_slicing,
        reason = "the bin index is checked against both window bounds"
    )]
    pub(super) const fn add(&mut self, x: Value) {
        let mut k = x.e.div_euclid(18);
        let mut m = x.m;
        if k + 10 <= self.low || m.bit_len() == 0 {
            return;
        }
        let scale = 10u128.pow(x.e.rem_euclid(18) as u32);
        let mut carry = 0;
        while m.bit_len() != 0 || carry != 0 {
            if k >= self.low + N as i64 {
                if k < self.next {
                    self.next = k;
                }
                return;
            }
            let (q, r) = div_small(m, BASE as u64);
            let block = r as u128 * scale + carry;
            carry = block / BASE as u128;
            let digit = (block % BASE as u128) as i128;
            if k >= self.low {
                let i = (k - self.low) as usize;
                if self.used <= i {
                    self.used = i + 1;
                }
                self.bins[i] += if x.neg { -digit } else { digit };
            }
            k += 1;
            m = q;
        }
    }
}

/// An inline scratch window plus the signed prefixes from lower windows.
pub(super) struct Bins {
    /// Raw digits for the current pass.
    block: Block<WINDOW>,
    /// Prefix assuming the exact sum is nonnegative.
    positive: Side,
    /// Prefix assuming the exact sum is negative.
    negative: Side,
}

impl Bins {
    /// Start at the least exponent of any term.
    pub(super) const fn new(e: i64) -> Self {
        Self {
            block: Block::new(e.div_euclid(18)),
            positive: Side {
                head: Head::EMPTY,
                carry: 0,
            },
            negative: Side {
                head: Head::EMPTY,
                carry: 0,
            },
        }
    }

    /// Lowest bin of the current window and the first one above it.
    pub(super) const fn window(&self) -> (i64, i64) {
        (self.block.low, self.block.low + WINDOW as i64)
    }

    /// Ask for a later window at a bin above the current one. An empty bin
    /// only costs a pass.
    pub(super) const fn later(&mut self, k: i64) {
        if k < self.block.next {
            self.block.next = k;
        }
    }

    /// Add an exact term to the current window.
    pub(super) const fn add(&mut self, x: Value) {
        self.block.add(x);
    }

    /// Finish a pass. Replay the inputs only when a higher window is occupied.
    #[expect(clippy::indexing_slicing, reason = "loop bounded by WINDOW")]
    pub(super) const fn advance(&mut self) -> bool {
        let mut i = 0;
        while i < self.block.used {
            let n = self.block.bins[i];
            self.positive.push(n, self.block.low + i as i64);
            self.negative.push(-n, self.block.low + i as i64);
            self.block.bins[i] = 0;
            i += 1;
        }
        let k = self.block.low + self.block.used as i64;
        self.block.used = 0;
        let more = self.block.next != i64::MAX;
        let end = if more { self.block.next } else { k + 2 };
        self.positive.gap(k, end);
        self.negative.gap(k, end);
        self.block.low = end;
        self.block.next = i64::MAX;
        more
    }

    /// Only the negative interpretation has a nonnegative final carry
    /// for a negative sum. Both interpretations are zero on cancellation.
    pub(super) const fn finish(&self, signs: u8, mode: Rounding) -> (Head, bool) {
        if self.positive.carry < 0 {
            return (self.negative.head, true);
        }
        let zero = self.positive.head.words[0] == 0;
        (
            self.positive.head,
            zero && (signs == 2 || (signs == 3 && matches!(mode, Rounding::Floor))),
        )
    }
}

/// Read the signed base-10^18 bins of an existing streaming accumulator.
/// The layout includes headroom for the full u64 count.
pub(crate) const fn stream_mean(
    words: &[i64],
    count: u64,
    low: i64,
    quantum: i64,
    signs: u8,
    mode: Rounding,
) -> Value {
    // Streaming digits are already strictly between -BASE and BASE.
    // The lower i digits together have magnitude at most BASE^i - 1,
    // so the last nonzero digit determines the sign before normalization.
    let mut rest = words;
    while let [lower @ .., 0] = rest {
        rest = lower;
    }
    let Some(&high) = rest.last() else {
        let neg = signs == 2 || (signs == 3 && matches!(mode, Rounding::Floor));
        return Value::new(neg, Wide::ZERO, quantum);
    };
    let neg = high < 0;
    let mut head = Head::EMPTY;
    let mut borrow = 0;
    let mut k = 0;
    while let [word, tail @ ..] = rest {
        // After the borrow the digit lies in [-BASE, BASE). A single
        // radix correction suffices, including across runs of zeros.
        let digit = (if neg { -*word } else { *word }) - borrow;
        borrow = (digit < 0) as i64;
        head.put((digit + borrow * BASE as i64) as u64, k);
        k += 1;
        rest = tail;
    }
    debug_assert!(borrow == 0);
    let mut v = head.divide(count).value(neg, quantum - low);
    v.e += low;
    v
}

#[cfg(test)]
mod tests {
    use super::{BASE, Bins, stream_mean};
    use crate::Rounding;

    /// Compare the single-sign reader with the independent slice kernel.
    #[test]
    fn streaming_borrows() {
        let mut seed = 17u64;
        let mut words = [0; 80];
        for i in 0..2000 {
            let mut reference = Bins::new(0);
            for (k, word) in words.iter_mut().enumerate() {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                *word = match seed % 12 {
                    0 => BASE as i64 - 1,
                    1 => 1 - BASE as i64,
                    2 => seed as i64 % BASE as i64,
                    _ => 0,
                };
                reference.positive.push(*word as i128, k as i64);
                reference.negative.push(-(*word as i128), k as i64);
            }
            let count = if i % 2 == 0 { u64::MAX } else { i + 1 };
            let (head, neg) = reference.finish(3, Rounding::Floor);
            let expected = head.divide(count).value(neg, 0);
            let actual = stream_mean(&words, count, 0, 0, 3, Rounding::Floor);
            assert_eq!(
                (actual.m, actual.e, actual.neg, actual.tail),
                (expected.m, expected.e, expected.neg, expected.tail)
            );
        }
        for (signs, mode, negative) in [
            (2, Rounding::HalfEven, true),
            (3, Rounding::Floor, true),
            (3, Rounding::Ceiling, false),
        ] {
            let zero = stream_mean(&[0; 32], 9, -70, -15, signs, mode);
            assert_eq!((zero.neg, zero.e), (negative, -15));
        }
    }
}
