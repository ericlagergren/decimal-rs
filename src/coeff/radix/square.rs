//! Known squares in base 10^19. The caller owns the output and scratch.
use super::{
    column_split, mul, ntt,
    recursive::{combine, difference, eval, interpolate},
    school, transform_len,
};

/// Tiny rows avoid the cost of normalizing each diagonal.
const ROW: usize = 14;
/// Squares have a cheaper leaf than general products.
const KAR: usize = 128;
/// First square width using five evaluations instead of three.
const TOOM: usize = 384;
/// Transform setup competes with cheaper recursive squares. Keep
/// this crossover independent of general multiplication.
const TRANSFORM: usize = if cfg!(target_arch = "aarch64") {
    512
} else {
    960
};

/// Square transforms, including the existing short high-window repair.
const fn use_transform(n: usize) -> bool {
    n >= TRANSFORM && n <= ntt::LIMIT
}

/// Scratch words excluding the output. Above the transform limit, a
/// recursive child can still need the full 12-word-per-input NTT bound.
pub(super) const fn workspace(n: usize) -> usize {
    if n > ntt::LIMIT {
        12 * n
    } else if use_transform(n) {
        4 * n + 2 * transform_len(n)
    } else if n >= TOOM {
        7 * n
    } else if n >= KAR {
        6 * n
    } else {
        0
    }
}

/// Fill all 2n words, including a possible high zero.
pub(super) const fn write(z: &mut [u64], a: &[u64], s: &mut [u64]) {
    let n = a.len();
    if use_transform(n) {
        ntt::apply::<true>(z, a, a, s, transform_len(n));
    } else if n >= TOOM {
        toom(z, a, s);
    } else if n >= KAR {
        kar(z, a, s);
    } else if n < ROW {
        school(z, a, a);
    } else {
        triangle(z, a);
    }
}

/// One absolute difference. Its sign disappears on squaring.
const fn kar(z: &mut [u64], a: &[u64], s: &mut [u64]) {
    let h = a.len().div_ceil(2);
    let (a0, a1) = a.split_at(h);
    let (lo, hi) = z.split_at_mut(2 * h);
    write(lo, a0, s);
    write(hi, a1, s);
    let (mid, s) = s.split_at_mut(2 * h + 1);
    let (d, s) = s.split_at_mut(2 * h + 1);
    let x = mid.split_at_mut(h).0;
    difference(x, a0, a1);
    write(d.split_at_mut(2 * h).0, x, s);
    combine(z, mid, d, h, false);
}

/// One evaluation buffer instead of two. The three interior point
/// squares remain live while computing the two endpoint squares.
const fn toom(z: &mut [u64], a: &[u64], s: &mut [u64]) {
    let h = a.len().div_ceil(3);
    let e = h + 1;
    let (odd, s) = s.split_at_mut(2 * e);
    let (even, s) = s.split_at_mut(2 * e);
    let (two, s) = s.split_at_mut(2 * e);
    let (x, s) = s.split_at_mut(e);
    eval::<1>(x, a, h);
    write(odd, x, s);
    eval::<-1>(x, a, h);
    write(even, x, s);
    eval::<2>(x, a, h);
    write(two, x, s);
    let (lo, rest) = z.split_at_mut(2 * h);
    let hi = rest.split_at_mut(2 * h).1;
    write(lo, a.split_at(h).0, s);
    write(hi, a.split_at(2 * h).1, s);
    interpolate(z, h, odd, even, two, false);
}

/// Each column has one pair (i,j) and its mirror for i < j, plus
/// an unpaired term for even k. Double the entire extended accumulator
/// before adding that term and the carry, never a single u128 product.
const fn triangle(z: &mut [u64], a: &[u64]) {
    let n = a.len();
    let mut carry = 0u128;
    let mut k = 0;
    while k < 2 * n - 1 {
        let start = (k + 1).saturating_sub(n);
        let count = k.div_ceil(2) - start;
        let left = a.split_at(start).1.split_at(count).0;
        let right = a.split_at(k / 2 + 1).1.split_at(count).0;
        let mut low = 0u128;
        let mut wraps = 0u64;
        let mut i = 0;
        while i < count {
            let (v, c) = low.overflowing_add(mul(left[i], right[count - 1 - i]));
            wraps += c as u64;
            low = v;
            i += 1;
        }
        wraps = (wraps << 1) | (low >> 127) as u64;
        let center = if k & 1 == 0 {
            mul(a[k / 2], a[k / 2])
        } else {
            0
        };
        // carry <= n*(B-1), so center+carry fits even for maximum digits.
        let (v, c) = (low << 1).overflowing_add(center + carry);
        (carry, z[k]) = column_split(wraps + c as u64, v);
        k += 1;
    }
    debug_assert!(carry < super::B);
    z[k] = carry as u64;
}

#[test]
fn triangle_columns() {
    use alloc::vec;

    use num_bigint::BigUint;

    use super::BASE;

    const MAX: u64 = BASE - 1;
    const SAMPLE: [u64; 6] = {
        let mut out = [0; 6];
        triangle(&mut out, &[MAX; 3]);
        out
    };
    assert_eq!(SAMPLE, [1, 0, 0, MAX - 1, MAX, MAX]);
    let value = |x: &[u64]| x.iter().rev().fold(BigUint::ZERO, |a, &b| a * BASE + b);
    for n in 1..=KAR + 1 {
        let mut a = vec![MAX; n];
        let mut out = vec![u64::MAX; 2 * n];
        for pattern in 0..3 {
            if pattern == 1 {
                for v in a.iter_mut().step_by(2) {
                    *v = 0;
                }
            }
            if pattern == 2 {
                a.fill(0);
                a[n - 1] = 1;
            }
            let x = value(&a);
            let want = &x * &x;
            triangle(&mut out, &a);
            assert_eq!(value(&out), want);
            out.fill(u64::MAX);
            write(&mut out, &a, &mut vec![u64::MAX; workspace(n)]);
            assert!(out.iter().all(|&d| d < BASE));
            assert_eq!(value(&out), want);
        }
    }
}

/// Force linear transforms and every side of the cyclic repair boundary.
/// Check exact-size, dirty scratch and both end canaries.
#[test]
fn transform_squares() {
    use alloc::vec;

    use num_bigint::BigUint;

    use super::{BASE, NTT, product, space};

    let mut seed = 0x84ed_2901_u64;
    for n in [
        TRANSFORM - 1,
        TRANSFORM,
        TRANSFORM + 1,
        NTT - 1,
        NTT,
        NTT + 1,
        511,
        512,
        513,
        575,
        576,
        577,
        639,
        640,
        641,
        831,
        832,
        833,
        1023,
        1024,
        1025,
        1279,
        1280,
        1281,
        2047,
        2048,
        2049,
    ] {
        let mut a = vec![BASE - 1; n];
        for pattern in 0..2 {
            if pattern == 1 {
                for word in &mut a {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    *word = seed % BASE;
                }
            }
            let mut expected = vec![0; 2 * n];
            product(&mut expected, &a, &a, &mut vec![0; space(n)]);
            let len = transform_len(n);
            let need = 4 * n + 2 * len;
            let mut tmp = vec![u64::MAX; need + 2];
            let mut z = vec![u64::MAX; 2 * n];
            ntt::apply::<true>(&mut z, &a, &a, &mut tmp[1..=need], len);
            assert_eq!(z, expected, "length {n}");
            assert_eq!((tmp[0], tmp[need + 1]), (u64::MAX, u64::MAX));
            if use_transform(n) {
                assert_eq!(workspace(n), need);
            }
            let value = |x: &[u64]| x.iter().rev().fold(BigUint::ZERO, |v, &d| v * BASE + d);
            assert_eq!(value(&z), value(&a).pow(2));
        }
    }
}

/// Force each recursive schedule even where the top-level dispatch
/// selects another algorithm. Exercise a zero difference, a negative
/// evaluation at -1 and a truncated last third.
#[test]
fn recursive_squares() {
    use alloc::vec;

    use num_bigint::BigUint;

    use super::BASE;

    let value = |x: &[u64]| x.iter().rev().fold(BigUint::ZERO, |v, &d| v * BASE + d);
    for n in [
        KAR - 1,
        KAR,
        KAR + 1,
        2 * KAR - 1,
        2 * KAR,
        2 * KAR + 1,
        TOOM - 1,
        TOOM,
        TOOM + 1,
        TOOM + 2,
        511,
        577,
        832,
    ] {
        let h = n.div_ceil(3);
        let mut a = vec![BASE - 1; n];
        for pattern in 0..3 {
            if pattern == 1 {
                a.fill(0);
                a[h..2 * h].fill(BASE - 1);
                a[n - 1] = 1;
            }
            if pattern == 2 {
                a.fill(0);
                a[..2 * h].fill(BASE - 1);
            }
            let want = value(&a).pow(2);
            let mut z = vec![BASE; 2 * n];
            let mut s = vec![u64::MAX; 12 * n + 2];
            for mode in 0..3 {
                z.fill(BASE);
                s.fill(u64::MAX);
                let cap = if mode == 0 { workspace(n) } else { 12 * n };
                let tmp = &mut s[1..1 + cap];
                match mode {
                    0 => write(&mut z, &a, tmp),
                    1 => kar(&mut z, &a, tmp),
                    _ => toom(&mut z, &a, tmp),
                }
                assert_eq!(value(&z), want);
                assert!(z.iter().all(|&d| d < BASE));
                assert_eq!((s[0], s[1 + cap]), (u64::MAX, u64::MAX));
            }
        }
    }
}
