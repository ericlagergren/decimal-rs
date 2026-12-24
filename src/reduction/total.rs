//! Exact sums of nearby decimals in one pass over the inputs.
//!
//! A sum is one signed integer at the finest exponent so far. That needs no
//! digits, unlike the windows in [`super::bins`], but the exponents have to
//! stay close enough together for a small buffer. None or false stands for a
//! sum that does not, which the caller then replays in windows.
#![expect(
    clippy::indexing_slicing,
    reason = "every index is below a length that was checked against the buffer"
)]

use super::bins::trim;
use crate::{
    bounded::{Value, Wide},
    limbs::{digit, inverse, inverse_pair},
};

/// Largest power of ten in a word.
const WORD: u32 = 19;

/// An upper bound on the bits that a factor of 10^n adds.
const fn growth(n: u64) -> u64 {
    n * 10 / 3 + 1
}

/// Number of limbs up to the last nonzero one.
const fn length(a: &[u64]) -> usize {
    let mut n = a.len();
    while n > 0 && a[n - 1] == 0 {
        n -= 1;
    }
    n
}

/// Number of bits.
const fn bits(a: &[u64]) -> u64 {
    match length(a) {
        0 => 0,
        n => 64 * n as u64 - a[n - 1].leading_zeros() as u64,
    }
}

/// Multiply the first n limbs by 10^places. Return the new length. The
/// caller has checked that the product fits.
const fn scale(a: &mut [u64], mut n: usize, mut places: u64) -> usize {
    while places > 0 {
        let k = if places > WORD as u64 {
            WORD
        } else {
            places as u32
        };
        let ten = 10u64.pow(k);
        let (mut carry, mut i) = (0, 0);
        while i < n {
            let t = a[i] as u128 * ten as u128 + carry as u128;
            a[i] = t as u64;
            carry = (t >> 64) as u64;
            i += 1;
        }
        if carry != 0 {
            a[n] = carry;
            n += 1;
        }
        places -= k as u64;
    }
    n
}

/// Sum of signed terms.
#[derive(Clone, Copy)]
pub(super) struct Total<const L: usize> {
    /// Magnitudes of the positive and of the negative terms.
    sums: [[u64; L]; 2],
    /// Exponent of both sums, or the largest integer before the first term.
    e: i64,
    /// Every aligned term is below 2^top. The last limb is free for the
    /// carries of up to 2^64 terms.
    top: u64,
}

impl<const L: usize> Total<L> {
    /// No terms.
    pub(super) const ZERO: Self = Self {
        sums: [[0; L]; 2],
        e: i64::MAX,
        top: 0,
    };

    /// Largest number of bits in an aligned term.
    const MOST: u64 = 64 * (L as u64 - 1);

    /// Add an exact term. Return false if the buffer is too short.
    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) const fn add(&mut self, x: &Value) -> bool {
        let m = x.m.as_limbs();
        let mut n = length(m);
        if n == 0 {
            return true;
        }
        if x.e != self.e && !self.align(x.e) {
            return false;
        }
        let gap = (x.e - self.e) as u64;
        let mut top = 64 * n as u64;
        if gap != 0 {
            top += growth(gap);
        }
        if top > Self::MOST {
            // Count the leading zeros only for a term that needs it.
            top -= m[n - 1].leading_zeros() as u64;
            if top > Self::MOST {
                return false;
            }
        }
        if top > self.top {
            self.top = top;
        }
        let sum = &mut self.sums[x.neg as usize];
        if gap == 0 {
            accumulate(sum, m, n);
        } else {
            let mut term = [0; L];
            let mut i = 0;
            while i < n {
                term[i] = m[i];
                i += 1;
            }
            n = scale(&mut term, n, gap);
            accumulate(sum, &term, n);
        }
        true
    }

    /// Lower the exponent to that of a new term.
    #[cold]
    const fn align(&mut self, e: i64) -> bool {
        if self.e == i64::MAX {
            self.e = e;
        }
        if e >= self.e {
            return e - self.e <= (20 * L) as i64;
        }
        let gap = (self.e - e) as u64;
        if gap > 20 * L as u64 || self.top + growth(gap) > Self::MOST {
            return false;
        }
        self.top += growth(gap);
        self.e = e;
        let mut i = 0;
        while i < 2 {
            let n = length(&self.sums[i]);
            scale(&mut self.sums[i], n, gap);
            i += 1;
        }
        true
    }

    /// Magnitude of the sum and whether it is negative.
    pub(super) const fn finish(&self) -> ([u64; L], bool) {
        let [a, b] = &self.sums;
        let mut i = L;
        let mut neg = false;
        while i > 0 {
            i -= 1;
            if a[i] != b[i] {
                neg = a[i] < b[i];
                break;
            }
        }
        let (a, b) = if neg { (b, a) } else { (a, b) };
        let (mut z, mut borrow, mut i) = ([0; L], false, 0);
        while i < L {
            let (t, c) = a[i].overflowing_sub(b[i]);
            let (t, d) = t.overflowing_sub(borrow as u64);
            z[i] = t;
            borrow = c | d;
            i += 1;
        }
        (z, neg)
    }

    /// Exponent of the sum, if there was a nonzero term.
    pub(super) const fn exponent(&self) -> i64 {
        self.e
    }
}

/// Add n limbs. The sum fits because the last limb only takes carries.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn accumulate<const L: usize>(sum: &mut [u64; L], x: &[u64], n: usize) {
    let (mut carry, mut i) = (false, 0);
    while i < n {
        let (t, c) = sum[i].overflowing_add(x[i]);
        let (t, d) = t.overflowing_add(carry as u64);
        sum[i] = t;
        carry = c | d;
        i += 1;
    }
    while carry {
        (sum[i], carry) = sum[i].overflowing_add(1);
        i += 1;
    }
}

/// Limbs of a scaled operand. A sum has at most 16 limbs, and the dividend
/// has at most 300 bits more than the divisor.
const WORK: usize = 24;

/// Bits of the quotient, within a few. That is at least 80 digits, more than
/// any destination keeps, and fits [`Wide`].
const QUOTIENT: i64 = 280;

/// Quotient of nonzero integers times 10^e, with a sticky tail. Without a
/// tail the exponent is as close to the preferred one as possible.
pub(super) const fn ratio(n: &[u64], d: &[u64], e: i64, neg: bool, preferred: i64) -> Value {
    // 1233 / 4096 is just below the decimal logarithm of two.
    let k = (QUOTIENT + bits(d) as i64 - bits(n) as i64) * 1233 / 4096;
    let (mut a, mut b) = ([0; WORK], [0; WORK]);
    let (mut p, mut q) = (length(n), length(d));
    let mut i = 0;
    while i < p {
        a[i] = n[i];
        i += 1;
    }
    i = 0;
    while i < q {
        b[i] = d[i];
        i += 1;
    }
    if k >= 0 {
        p = scale(&mut a, p, k as u64);
    } else {
        q = scale(&mut b, q, -k as u64);
    }
    let (m, tail) = divide(a, p, b, q);
    let v = Value {
        m: Wide::from_limbs(m),
        e: e - k,
        neg,
        tail,
    };
    trim(v, preferred)
}

/// Shift left by less than 64 bits.
const fn shifted(a: [u64; WORK], n: usize, s: u32) -> [u64; WORK] {
    if s == 0 {
        return a;
    }
    let (mut z, mut low, mut i) = ([0; WORK], 0, 0);
    while i <= n {
        z[i] = a[i] << s | low;
        low = a[i] >> (64 - s);
        i += 1;
    }
    z
}

/// Long division of p limbs by q limbs, for a quotient of at most eight.
/// Return whether there is a remainder.
const fn divide(a: [u64; WORK], p: usize, b: [u64; WORK], q: usize) -> ([u64; 8], bool) {
    let mut z = [0; 8];
    if p < q {
        return (z, true);
    }
    let s = b[q - 1].leading_zeros();
    let (a, b) = (shifted(a, p, s), shifted(b, q, s));
    let v = if q == 1 {
        inverse(b[0])
    } else {
        inverse_pair((b[q - 1] as u128) << 64 | b[q - 2] as u128)
    };
    // The bits shifted out at the top are below the leading limb of b.
    let mut j = p - q + 1;
    let (mut rem, mut i) = ([0; WORK], 0);
    while i < q {
        rem[i] = a[j + i];
        i += 1;
    }
    while j > 0 {
        j -= 1;
        (z[j], rem) = digit(rem, a[j], &b, v, q);
    }
    (z, length(&rem) != 0)
}

#[cfg(all(test, feature = "alloc"))]
mod tests {
    use std::vec::Vec;

    use super::{Total, Value, Wide, bits, ratio};
    use crate::BigUint;

    /// Read little-endian limbs.
    fn big(a: &[u64]) -> BigUint {
        BigUint::from_bytes_le(&a.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>())
    }

    fn ten(n: u64) -> BigUint {
        BigUint::from(10u8).pow(n as u32)
    }

    /// Random limbs up to a random length, with runs of zeros and ones.
    fn limbs<const N: usize>(state: &mut u64) -> [u64; N] {
        let mut next = || {
            *state ^= *state << 13;
            *state ^= *state >> 7;
            *state ^= *state << 17;
            *state
        };
        let n = next() as usize % N + 1;
        let mut a = [0; N];
        for limb in a.iter_mut().take(n) {
            *limb = match next() % 6 {
                0 => 0,
                1 => u64::MAX,
                2 => next() >> (next() % 64),
                _ => next(),
            };
        }
        a
    }

    fn check_sums<const L: usize>() {
        let mut state = L as u64;
        let (mut full, mut short) = (0, 0);
        for _ in 0..4000 {
            let mut total = Total::<L>::ZERO;
            // Both sums at the finest exponent that can occur.
            let mut want = [BigUint::ZERO, BigUint::ZERO];
            const LEAST: i64 = -300;
            loop {
                let m = limbs::<8>(&mut state);
                let e =
                    (state >> 8) as i64 % (8 * L as i64) - (state >> 20) as i64 % (14 * L as i64);
                let x = Value::new(state >> 40 & 1 == 0, Wide::from_limbs(m), e);
                if !total.add(&x) {
                    // The term or the whole range of exponents must be long.
                    let low = total.exponent().min(e);
                    let span = (total.exponent().max(e) - low) as u64;
                    assert!(bits(&m).max(total.top) + 10 * span / 3 + 130 > 64 * L as u64);
                    short += 1;
                    break;
                }
                want[usize::from(x.neg)] += big(&m) * ten((e - LEAST) as u64);
                let (z, neg) = total.finish();
                let z = big(&z) * ten((total.exponent().min(200) - LEAST) as u64);
                let [a, b] = &want;
                assert_eq!(
                    (z, neg),
                    if a >= b {
                        (a - b, false)
                    } else {
                        (b - a, true)
                    }
                );
                full += 1;
                if state >> 50 & 7 == 0 {
                    break;
                }
            }
        }
        assert!(full > 1000 && short > 100, "{full} {short}");
    }

    #[test]
    fn sums_match_big_integers() {
        check_sums::<8>();
        check_sums::<16>();
    }

    #[test]
    fn ratios_match_big_integers() {
        let mut state = 3;
        for i in 0..40_000 {
            let mut n = limbs::<16>(&mut state);
            let mut d = limbs::<16>(&mut state);
            if i % 3 == 0 {
                // An exact quotient by a short divisor.
                let q = limbs::<3>(&mut state);
                let m = limbs::<3>(&mut state);
                n = [0; 16];
                let z = (big(&q) * big(&m)).to_u64_digits();
                n.iter_mut().zip(z).for_each(|(a, b)| *a = b);
                d = [0; 16];
                d.iter_mut().zip(m).for_each(|(a, b)| *a = b);
            }
            if bits(&n) == 0 || bits(&d) == 0 {
                continue;
            }
            let preferred = i64::from(i % 90) - 60;
            let v = ratio(&n, &d, 5, i % 2 == 0, preferred);
            let shift = 5 - v.e;
            let (mut a, mut b) = (big(&n), big(&d));
            if shift >= 0 {
                a *= ten(shift as u64);
            } else {
                b *= ten(-shift as u64);
            }
            let (q, rem) = (&a / &b, &a % &b);
            assert_eq!(big(v.m.as_limbs()), q);
            assert_eq!((v.tail, v.neg), (rem != BigUint::ZERO, i % 2 == 0));
            if v.tail {
                assert!(q >= ten(79));
            } else if v.e < preferred {
                assert_ne!(&q % 10u8, BigUint::ZERO, "every zero is removed");
            }
        }
    }
}
