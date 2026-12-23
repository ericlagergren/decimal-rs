//! Replay a slice in windows of signed base-10^18 digits. Exponent gaps
//! between windows consume constant space and bounded work.

use crate::{
    Rounding,
    bounded::{Value, Wide, div_small, scale_256},
    inspect::zeros,
    integer::extend,
};

/// Same radix as the streaming ExactSum and ExactDot accumulators.
const BASE: i128 = 1_000_000_000_000_000_000;
/// Twelve bins keep at least 199 significant digits before division.
const KEEP: usize = 12;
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
        reason = "indices are in the twelve-word prefix"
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

/// An inline scratch window plus the signed prefixes from lower windows.
pub(super) struct Bins {
    /// Raw aligned digits. Even three contributions per slice element,
    /// each below BASE, fit i128 for all supported address widths.
    bins: [i128; WINDOW],
    /// Exclusive upper bound on live slots.
    used: usize,
    /// Lowest bin in this pass.
    low: i64,
    /// Next occupied bin beyond this pass.
    next: i64,
    /// Prefix assuming the exact sum is nonnegative.
    positive: Side,
    /// Prefix assuming the exact sum is negative.
    negative: Side,
}

impl Bins {
    /// Start at the least exponent of any term.
    pub(super) const fn new(e: i64) -> Self {
        Self {
            bins: [0; WINDOW],
            used: 0,
            low: e.div_euclid(18),
            next: i64::MAX,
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
            if k >= self.low + WINDOW as i64 {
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

    /// Finish a pass. Replay the inputs only when a higher window is occupied.
    #[expect(clippy::indexing_slicing, reason = "loop bounded by WINDOW")]
    pub(super) const fn advance(&mut self) -> bool {
        let mut i = 0;
        while i < self.used {
            let n = self.bins[i];
            self.positive.push(n, self.low + i as i64);
            self.negative.push(-n, self.low + i as i64);
            self.bins[i] = 0;
            i += 1;
        }
        let k = self.low + self.used as i64;
        self.used = 0;
        let more = self.next != i64::MAX;
        let end = if more { self.next } else { k + 2 };
        self.positive.gap(k, end);
        self.negative.gap(k, end);
        self.low = end;
        self.next = i64::MAX;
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
    let mut bins = Bins::new(0);
    let mut rest = words;
    let mut k = 0;
    while let [word, tail @ ..] = rest {
        bins.positive.push(*word as i128, k);
        bins.negative.push(-(*word as i128), k);
        k += 1;
        rest = tail;
    }
    let (head, neg) = bins.finish(signs, mode);
    let mut v = head.divide(count).value(neg, quantum - low);
    v.e += low;
    v
}
