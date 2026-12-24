//! Lehmer reduction for promoted magnitudes. Only the two scratch vectors
//! are updated during a batch. The inline kernel shares the predictor.
use alloc::vec::Vec;
use core::mem::swap;

use crate::{BigUint, cancel};

/// Coefficients of a linear combination of the two original magnitudes.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Row(pub(super) i128, pub(super) i128);

/// First row of the identity.
const TOP: Row = Row(1, 0);
/// Second row of the identity.
const BOTTOM: Row = Row(0, 1);

/// A small Euclidean transform in row-major order.
#[derive(Clone, Copy)]
struct Block(i64, i64, i64, i64);

/// Require residuals of at least 2^33. For each accepted step the input
/// x is a nonnegative linear combination of the new residuals (inverse
/// matrix), so each coefficient in the forward matrix is below 2^31.
/// Trial quotients are at most 31 bits as well.
#[inline]
const fn block(mut x: u64, mut y: u64) -> Block {
    let (mut a, mut b, mut c, mut d) = (1i64, 0i64, 0i64, 1i64);
    while y >= 1 << 33 {
        let q = (x / y) as i64;
        let r = x % y;
        // Split y into r and y-r. When r > y/2 this also consumes
        // the next quotient (one) without another division. Otherwise
        // it removes one from the next quotient. Both rows stay guarded.
        let t = y - r;
        let smaller = if r < t { r } else { t };
        let (u, v) = (a - q * c, b - q * d);
        if smaller < 1 << 33 {
            if r >= 1 << 33 {
                return Block(c, d, u, v);
            }
            break;
        }
        let (w, z) = (c - u, d - v);
        x = if r > t { r } else { t };
        y = smaller;
        (a, b, c, d) = (
            if r > t { u } else { w },
            if r > t { v } else { z },
            if r > t { w } else { u },
            if r > t { z } else { v },
        );
    }
    Block(a, b, c, d)
}

/// Reconstruct an exact residual of two 128-bit prefixes. The block
/// guard bounds it between zero and the original leading pair, hence
/// the low 128 bits contain the entire result even if products wrap.
#[inline]
const fn residual(a: i64, b: i64, x: u128, y: u128) -> u128 {
    x.wrapping_mul(a as u128)
        .wrapping_add(y.wrapping_mul(b as u128))
}

/// Compose two predictions before making one pass over the limbs.
/// The first transform loses less than 2^31 units of 2^64 to
/// truncation, so its exact residuals exceed 2^96. In the second
/// window each omitted suffix (including the original low limbs) has
/// magnitude below two units. A row amplifies that by less than 2^32,
/// leaving both final residuals positive under the 2^33 guard.
pub(super) const fn batch(x: u128, y: u128) -> (Row, Row) {
    let Block(a, b, c, d) = block((x >> 64) as u64, (y >> 64) as u64);
    if b == 0 {
        return (TOP, BOTTOM);
    }
    let f = residual(a, b, x, y);
    let s = residual(c, d, x, y);
    debug_assert!(f >= 1 << 96 && s >= 1 << 96);
    let shift = 64 - f.leading_zeros();
    if s >= f {
        return (Row(a as i128, b as i128), Row(c as i128, d as i128));
    }
    let Block(e, g, h, i) = block((f >> shift) as u64, (s >> shift) as u64);
    (
        Row((e * a + g * c) as i128, (e * b + g * d) as i128),
        Row((h * a + i * c) as i128, (h * b + i * d) as i128),
    )
}

/// Largest quotient leaving a residual of at least 2^63. For the
/// usual short residuals drop 32 bits from both operands. The trial
/// quotient is below 2^32, so the omitted low divisor bits contribute
/// less than 2^64, at most one divisor. Reuse the checked product.
#[inline]
const fn guarded_step(u: u128, v: u128) -> (u128, u128) {
    debug_assert!(u >= v && v >= 1 << 64);
    let limit = u - (1 << 63);
    if u < 1 << 96 {
        let q = ((limit >> 32) as u64 / (v >> 32) as u64) as u128;
        let p = q * v;
        if p > limit {
            return (q - 1, u - (p - v));
        }
        return (q, u - p);
    }
    let q = limit / v;
    (q, u - q * v)
}

/// For long inputs, amortize the next full sweep by spending the
/// remaining coefficient headroom on exact 128-bit prefix steps.
/// Each omitted suffix is in [0,1) prefix units. Opposite signs and
/// multipliers below 2^63 keep the error strictly below 2^63.
/// With v >= 2^64 the trial quotient fits u64, so a trial row fits
/// i128 even before checking that both entries fit the sweep.
const fn extend(x: u128, y: u128, mut f: Row, mut s: Row) -> (Row, Row) {
    if f.1 == 0 {
        return (f, s);
    }
    let a = residual(f.0 as i64, f.1 as i64, x, y);
    let b = residual(s.0 as i64, s.1 as i64, x, y);

    let (mut u, mut v) = (a, b);
    if v > u {
        (f, s, u, v) = (s, f, v, u);
    }

    while v >= 1 << 64 {
        let (q, r) = guarded_step(u, v);
        if q == 0 {
            break;
        }
        let next = Row(f.0 - q as i128 * s.0, f.1 - q as i128 * s.1);
        if next.0.unsigned_abs() >= 1 << 63 || next.1.unsigned_abs() >= 1 << 63 {
            break;
        }
        (u, v, f, s) = (v, r, s, next);
        if r >= u {
            return (s, f);
        }
    }
    (f, s)
}
/// Read two aligned leading words, padding the high end of a shorter
/// operand. The third word supplies bits exposed by normalization.
pub(super) fn prefix(v: &[u64], len: usize, shift: u32) -> u128 {
    let mut words = v.iter().rev().copied();
    let pad = len - v.len();
    let a = if pad == 0 {
        words.next().unwrap_or(0)
    } else {
        0
    };
    let b = if pad <= 1 {
        words.next().unwrap_or(0)
    } else {
        0
    };
    let top = (a as u128) << 64 | b as u128;
    if shift == 0 || pad > 2 {
        return top;
    }
    (top << shift) | (words.next().unwrap_or(0) >> (64 - shift)) as u128
}

/// Convert little-endian scratch limbs to the portable BigUint constructor.
pub(super) fn pack(words: &[u64]) -> BigUint {
    BigUint::new(
        words
            .iter()
            .flat_map(|&x| [x as u32, (x >> 32) as u32])
            .collect(),
    )
}

/// At most two limbs, in little-endian order.
fn short(words: &[u64]) -> u128 {
    debug_assert!(words.len() <= 2);
    words.iter().rev().fold(0, |a, &w| (a << 64) | w as u128)
}

/// Remove high zero limbs before comparing lengths.
fn trim(words: &mut Vec<u64>) {
    while words.last() == Some(&0) {
        words.pop();
    }
}

/// Accumulate a positive product minus a negative product and the
/// previous signed carry. Both products are unsigned 64-by-64. Their
/// difference plus the carry fits i128 because each multiplier is
/// below 2^63 and each input limb is below 2^64.
#[inline]
pub(super) const fn difference(x: u64, a: u64, y: u64, b: u64, carry: i64) -> i128 {
    (x as u128 * a as u128) as i128 - (y as u128 * b as u128) as i128 + carry as i128
}

/// Beyond this length, saving a sweep repays a few prefix divisions.
const LONG: usize = 256;

/// Consecutive rows have opposite sign patterns. Normalize their
/// orientation once, then store each output over its positive input.
/// Restore the logical row order with a vector swap.
pub(super) fn apply(a: &mut Vec<u64>, b: &mut Vec<u64>, f: Row, s: Row) {
    let reverse = f.1 > 0;
    let (f, s) = if reverse { (s, f) } else { (f, s) };
    debug_assert!(f.0 >= 0 && f.1 <= 0 && s.0 <= 0 && s.1 >= 0);
    let (u, v, w, z) = (f.0 as u64, (-f.1) as u64, (-s.0) as u64, s.1 as u64);
    b.resize(a.len(), 0);
    let (mut c, mut d) = (0_i64, 0_i64);
    let mut step = |x: &mut u64, y: &mut u64| {
        let left = difference(*x, u, *y, v, c);
        let right = difference(*y, z, *x, w, d);
        *x = left as u64;
        *y = right as u64;
        c = (left >> 64) as i64;
        d = (right >> 64) as i64;
    };
    // Four pairs expose independent word products before the carries.
    let (mut aa, mut bb) = (a.as_mut_slice(), b.as_mut_slice());
    if aa.len() >= LONG {
        let (xs, xt) = aa.as_chunks_mut::<4>();
        let (ys, yt) = bb.as_chunks_mut::<4>();
        for (x, y) in xs.iter_mut().zip(ys) {
            for (u, v) in x.iter_mut().zip(y) {
                step(u, v);
            }
        }
        (aa, bb) = (xt, yt);
    }
    for (x, y) in aa.iter_mut().zip(bb) {
        step(x, y);
    }
    debug_assert_eq!((c, d), (0, 0));
    trim(a);
    trim(b);
    if reverse {
        swap(a, b);
    }
}

/// Euclidean fallback for very unequal operands and ambiguous prefixes.
fn remainder(a: &[u64], b: &[u64]) -> Vec<u64> {
    (pack(a) % pack(b)).to_u64_digits()
}

/// Reduce two unsigned integers, finishing in the shared machine kernel.
pub(super) fn gcd(a: &BigUint, b: &BigUint) -> BigUint {
    let (mut a, mut b) = (a.to_u64_digits(), b.to_u64_digits());
    loop {
        if a.len() < b.len() || (a.len() == b.len() && a.iter().rev().lt(b.iter().rev())) {
            swap(&mut a, &mut b);
        }
        if b.is_empty() {
            return pack(&a);
        }
        if a.len() <= 2 {
            return BigUint::from(cancel::gcd(short(&a), short(&b)));
        }
        if let [divisor] = b.as_slice() {
            let v = *divisor as u128;
            let r = a.iter().rev().fold(0, |r, &w| ((r << 64) | w as u128) % v);
            return BigUint::from(cancel::gcd(v, r));
        }
        let shift = a.last().copied().unwrap_or(0).leading_zeros();
        let x = prefix(&a, a.len(), shift);
        let y = prefix(&b, a.len(), shift);
        let (f, s) = batch(x, y);
        let (f, s) = if a.len() >= LONG {
            extend(x, y, f, s)
        } else {
            (f, s)
        };
        if f == TOP {
            a = remainder(&a, &b);
        } else {
            apply(&mut a, &mut b, f, s);
        }
    }
}

#[cfg(test)]
mod tests {
    use num_integer::Integer;

    use super::{BigUint, gcd};

    fn check(a: &BigUint, b: &BigUint) {
        assert_eq!(gcd(a, b), a.gcd(b));
        assert_eq!(gcd(b, a), a.gcd(b));
    }

    #[test]
    fn boundaries_and_skew() {
        for bits in [128usize, 129, 191, 192, 193, 255, 256, 257, 511, 1024, 4096] {
            let p = BigUint::from(1u8) << bits;
            for b in [
                BigUint::ZERO,
                BigUint::from(u64::MAX),
                &p - 1u8,
                &p + 1u8,
                &p << 173usize,
            ] {
                check(&(&p + 1u8), &b);
            }
            check(&(&p * 21u8), &(&p * 35u8));
        }
    }

    #[test]
    fn long_batches_and_shared_factors() {
        let (mut a, mut b) = (BigUint::from(1u8), BigUint::from(2u8));
        for i in 0..3100 {
            if i % 113 == 0 {
                check(&a, &b);
                check(&(&a * 105u8), &(&b * 105u8));
            }
            (a, b) = (&a + &b, a);
        }
    }

    #[test]
    fn mixed_limbs() {
        let mut seed = 813647u64;
        let mut sample = |n| {
            BigUint::new(
                (0..n)
                    .map(|_| {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        seed as u32
                    })
                    .collect(),
            )
        };
        for i in 0..360 {
            check(&sample(5 + i % 61), &sample(5 + i % 59));
        }
    }

    #[test]
    fn two_word_transforms() {
        use super::{batch, prefix};
        use crate::BigInt;
        for shift in 0..64 {
            let a = (BigUint::from(u128::MAX) << (129usize + shift)) + u64::MAX;
            let prefix_bits = a.bits() - 128;
            for b in [
                &a - 1u8,
                &a >> 65usize,
                (&a * 13u8) / 21u8,
                (&a * 0x9e3779b97f4a7c15u64) >> 64usize,
                (&a >> 30usize) + 1u8,
            ] {
                let (lhs, rhs) = (a.to_u64_digits(), b.to_u64_digits());
                let x = prefix(&lhs, lhs.len(), 63 - shift as u32);
                let y = prefix(&rhs, lhs.len(), 63 - shift as u32);
                assert_eq!(BigUint::from(x), &a >> prefix_bits);
                assert_eq!(BigUint::from(y), &b >> prefix_bits);
                let (r, t) = batch(x, y);
                assert_eq!((r.0 * t.1 - r.1 * t.0).abs(), 1);
                let (m, n) = (BigInt::from(a.clone()), BigInt::from(b.clone()));
                for row in [r, t] {
                    let value = &m * row.0 + &n * row.1;
                    assert!(value >= BigInt::ZERO && value <= m);
                }
                check(&a, &b);
            }
        }
    }

    #[test]
    fn guarded_quotient_correction_and_fallback() {
        use super::guarded_step;
        let guard = 1u128 << 63;
        let cutoff = 1u128 << 96;
        for v in [
            1u128 << 64,
            (1 << 64) + 1,
            (1 << 64) + u32::MAX as u128,
            cutoff - 1,
            cutoff,
            u128::MAX,
        ] {
            for q in [1u128, 2, 17, u32::MAX as u128, u64::MAX as u128] {
                for tail in [0, 1, guard - 1, guard, guard + 1, v - 1] {
                    let u = v.saturating_mul(q).saturating_add(tail);
                    let want = (u - guard) / v;
                    assert_eq!(guarded_step(u, v), (want, u - want * v));
                }
            }
            for u in [cutoff - 1, cutoff, cutoff + 1, u128::MAX] {
                if u >= v {
                    let want = (u - guard) / v;
                    assert_eq!(guarded_step(u, v), (want, u - want * v));
                }
            }
        }
        // Rounding down the divisor makes the estimate one too high.
        let v = (1u128 << 64) + 1;
        assert_eq!(guarded_step(v + guard - 1, v), (0, v + guard - 1));
    }

    #[test]
    fn long_batch_boundaries() {
        use super::{LONG, batch, extend};
        use crate::BigInt;
        let mut seed = 411265u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        for i in 0..4096 {
            let x = (next() as u128) << 64 | next() as u128 | 1 << 127;
            let y = ((next() as u128) << 64 | next() as u128) % x;
            let (u, v) = batch(x, y);
            let (p, q) = extend(x, y, u, v);
            assert_eq!((p.0 * q.1 - p.1 * q.0).abs(), 1);
            let a = (BigInt::from(x) << 64usize) + if i % 2 == 0 { u64::MAX } else { 0 };
            let b = (BigInt::from(y) << 64usize) + if i % 2 == 0 { 0 } else { u64::MAX };
            for r in [p, q] {
                assert!(r.0.unsigned_abs() < 1 << 63 && r.1.unsigned_abs() < 1 << 63);
                let z = &a * r.0 + &b * r.1;
                assert!(z >= BigInt::ZERO && z <= a);
            }
        }
        for n in [LONG - 1, LONG, LONG + 1, LONG + 2, LONG + 3, 1024] {
            let a = BigUint::new((0..2 * n).map(|_| next() as u32).collect());
            let b = BigUint::new((0..2 * n).map(|_| next() as u32).collect());
            check(&(&a * 105u8), &(&b * 105u8));
            check(&a, &(&a - 1u8));
        }
    }

    #[test]
    fn carry_extremes_and_row_order() {
        use super::{Row, apply, difference, pack};
        let k = i64::MAX as u64;
        let bound = (k as i128) << 64;
        assert_eq!(difference(u64::MAX, k, 0, 0, k as i64), bound);
        assert_eq!(difference(0, 0, u64::MAX, k, -(k as i64)), -bound);
        let b = (BigUint::from(1u8) << 256usize) - 1u8;
        let k = k - 1;
        let a = &b * k + 13u8;
        let (mut x, mut y) = (a.to_u64_digits(), b.to_u64_digits());
        apply(&mut x, &mut y, Row(0, 1), Row(1, -(k as i128)));
        assert_eq!(pack(&x), b);
        assert_eq!(pack(&y), BigUint::from(13u8));
        let (mut x, mut y) = (a.to_u64_digits(), b.to_u64_digits());
        apply(&mut x, &mut y, Row(1, -(k as i128)), Row(-1, k as i128 + 1));
        assert_eq!(pack(&x), BigUint::from(13u8));
        assert_eq!(pack(&y), &b - 13u8);
    }

    #[test]
    fn split_around_half_and_guard() {
        use super::{Block, block};
        const CUT: u64 = 1 << 33;
        for y in [CUT + 3, 2 * CUT, 5 * CUT, 1 << 61] {
            for r in [1, CUT - 1, CUT, y / 2 - 1, y / 2, y / 2 + 1, y - 1] {
                let x = 3 * y + r;
                let Block(a, b, c, d) = block(x, y);
                assert_eq!((a * d - b * c).abs(), 1);
                let (x, y) = (x as i128, y as i128);
                let f = x * a as i128 + y * b as i128;
                let s = x * c as i128 + y * d as i128;
                assert!(f >= s && s >= CUT as i128);
                assert!(a * b <= 0 && c * d <= 0 && a * c <= 0 && b * d <= 0);
            }
        }
    }
}
