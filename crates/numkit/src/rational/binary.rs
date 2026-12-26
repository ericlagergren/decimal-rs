//! Binary GCD batches for positive odd three- and four-word magnitudes.
//! Each step uses one word containing both a leading approximation and
//! exact low bits. Apply the accumulated transform to all four words once.

use super::{Wide, cancel, extend};

/// Low half first.
type Pair = (u128, u128);

/// Split an inline component into halves.
const fn halves(x: Wide) -> Pair {
    let [a, b, c, d, ..] = x.into_limbs();
    (super::join([a, b]), super::join([c, d]))
}

/// Undo the split for a rejected prediction.
const fn wide(x: Pair) -> Wide {
    let [a, b] = super::words(x.0);
    let [c, d] = super::words(x.1);
    Wide::from_limbs([a, b, c, d, 0, 0, 0, 0])
}

/// Combine the top 32 bits at a common scale with 32 exact low bits.
/// k is the number of leading zeros of the larger high half.
const fn window(x: Pair, k: u32) -> u64 {
    let top = (x.1 << k) | ((x.0 >> 1) >> (127 - k));
    ((top >> 64) as u64 & 0xffff_ffff_0000_0000) | x.0 as u32 as u64
}

/// Run batches until the word kernel takes over. If two leading windows
/// are too close or the first shift is too large, finish at full precision.
pub(super) const fn odd(a: Wide, b: Wide) -> Wide {
    let (mut x, mut y) = (halves(a), halves(b));
    while x.1 | y.1 != 0 {
        let k = (x.1 | y.1).leading_zeros();
        let (f, s, n) = steps(window(x, k), window(y, k));
        if n == 0 {
            return super::odd(wide(x), wide(y));
        }
        // GCD is symmetric. Exchange two packed coefficients once,
        // instead of selecting four whole operands inside the two rows.
        let (u, v, w, z) = orient(f, s);
        (x, y) = (apply(x, y, u, v, n), apply(y, x, w, z, n));
    }
    extend(finish(x.0, y.0))
}

/// Keep predicting shifts on the two-word tail. After a successful
/// batch both rows are positive odd integers bounded by the old maximum.
/// The same four-word update specializes away its high half here.
#[inline]
const fn finish(mut x: u128, mut y: u128) -> u128 {
    while (x | y) >> 64 != 0 {
        let k = (x | y).leading_zeros();
        let (f, s, n) = steps(prefix(x, k), prefix(y, k));
        if n == 0 {
            return cancel::gcd(x, y);
        }
        let (u, v, w, z) = orient(f, s);
        let a = (x, 0);
        let b = (y, 0);
        (x, y) = (apply(a, b, u, v, n).0, apply(b, a, w, z, n).0);
    }
    cancel::odd(x as u64, y as u64) as u128
}

/// Same common-scale high and exact low halves at two-word width.
const fn prefix(x: u128, k: u32) -> u64 {
    (((x << k) >> 64) as u64 & 0xffff_ffff_0000_0000) | x as u32 as u64
}

/// Rows encode signed coefficients (u,v) as u + 2^32 v modulo 2^64.
/// After n shifts both coefficients have magnitude at most 2^n. Each
/// subtraction consumes at least one shift, so 30 shifts leave both
/// signed fields unambiguous and at least two exact low bits.
const fn steps(mut x: u64, mut y: u64) -> (u64, u64, u32) {
    let (mut f, mut s) = (1u64, 1u64 << 32);
    let mut n = 0;
    loop {
        let t = x.wrapping_sub(y).trailing_zeros();
        let d = x.abs_diff(y);
        // In units of the leading word the initial absolute error is
        // below 2^32. Subtracting and halving adds at most one unit.
        // The guard therefore certifies the order of the exact inputs.
        if n + t > 30 || d < (1 << 34) {
            break;
        }
        n += t;
        let (u, v) = if x > y { (f, s) } else { (s, f) };
        y = if x > y { y } else { x };
        x = d >> t;
        f = u.wrapping_sub(v);
        s = v << t;
    }
    (f, s, n)
}

/// Each step subtracts one row from the other and scales the
/// unchanged row. The two sign patterns (+,-) and (-,+) persist,
/// allowing a zero on the untouched axis. After the first subtraction
/// the first row has no zero coefficient.
#[inline]
const fn orient(f: u64, s: u64) -> (u64, u64, u64, u64) {
    let (x, y) = if f as i32 > 0 { (f, s) } else { (s, f) };
    let a = x as i32 as i64;
    let b = (x as i64 - a) >> 32;
    let c = y as i32 as i64;
    let d = (y as i64 - c) >> 32;
    debug_assert!(a > 0 && b <= 0 && c <= 0 && d > 0);
    (a as u64, (-b) as u64, d as u64, (-c) as u64)
}

/// Evaluate (u*a-v*b)/2^n. Retain the carry above bit 255.
/// The shift is in 1..=30, so every output word spans at most two
/// adjacent input words. The mask exposes that bound to the compiler.
#[inline]
const fn apply(a: Pair, b: Pair, u: u64, v: u64, n: u32) -> Pair {
    debug_assert!(n > 0 && n <= 30);
    let n = n & 31;
    let p = cancel::difference(a.0 as u64, u, b.0 as u64, v, 0);
    let q = cancel::difference(
        (a.0 >> 64) as u64,
        u,
        (b.0 >> 64) as u64,
        v,
        (p >> 64) as i64,
    );
    let t = cancel::difference(a.1 as u64, u, b.1 as u64, v, (q >> 64) as i64);
    let h = cancel::difference(
        (a.1 >> 64) as u64,
        u,
        (b.1 >> 64) as u64,
        v,
        (t >> 64) as i64,
    );
    let lo = p as u64 as u128 | (q as u128) << 64;
    let mid = q as u64 as u128 | (t as u128) << 64;
    let hi = t as u64 as u128 | (h as u128) << 64;
    debug_assert!(h >= 0 && h >> (64 + n) == 0 && lo.trailing_zeros() >= n);
    (
        super::join([(lo >> n) as u64, (mid >> n) as u64]),
        super::join([(hi >> n) as u64, (h >> n) as u64]),
    )
}

#[cfg(test)]
mod tests {
    use super::{Wide, apply, odd, orient, steps};

    #[test]
    fn row_order_and_top_carry() {
        const U: u64 = 1 << 32;
        // Rows (1,-1) and (0,2), or (-1,1) and (2,0).
        assert_eq!(orient(1u64.wrapping_sub(U), 2 * U), (1, 1, 2, 0));
        assert_eq!(orient(U - 1, 2), (2, 0, 1, 1));
        let x = (u128::MAX, u128::MAX);
        for n in 1..=30 {
            assert_eq!(apply(x, (0, 0), 1 << n, 0, n), x);
            let y = (u128::MAX - (1 << n), 0);
            assert_eq!(
                apply(x, y, 1, 1, n),
                (1 | (u128::MAX << (128 - n)), u128::MAX >> n)
            );
        }
    }

    #[test]
    fn two_word_tail() {
        const G: u128 = super::finish(u128::MAX, u128::MAX / 3);
        assert_eq!(G, u128::MAX / 3);
        for bit in 64..128 {
            let x = (1u128 << bit) | 1;
            for y in [
                x,
                x - 2,
                x - 4,
                1,
                3,
                257,
                (1 << 63) + 1,
                u64::MAX as u128,
                u128::MAX,
            ] {
                let (mut a, mut b) = (x, y);
                while b != 0 {
                    (a, b) = (b, a % b);
                }
                assert_eq!(super::finish(x, y), a);
                assert_eq!(super::finish(y, x), a);
            }
        }
    }

    #[test]
    fn shift_budget_and_order_guard() {
        const A: u64 = 1 << 63;
        assert_eq!(steps(A + (1 << 30) + 1, 1).2, 30);
        assert_eq!(steps(A + (1 << 31) + 1, 1).2, 0);
        assert_eq!(steps(A + 3, A + 1).2, 0);
        assert_eq!(steps(1, 1).2, 0);
        const X: Wide = Wide::from_limbs([3, 0, 0, 1, 0, 0, 0, 0]);
        const Y: Wide = Wide::from_limbs([1, 0, 0, 1, 0, 0, 0, 0]);
        const G: Wide = odd(X, Y);
        assert_eq!(G, Wide::ONE);
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn against_unbounded_gcd() {
        use num_integer::Integer;

        use crate::BigUint;
        let mut state = 0x317e_63d0_9a02_b153u64;
        let mut word = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for width in 129..=256 {
            for shift in [0, 1, 2, 7, 29, 30, 31, 32, 63, 64, 95, 127] {
                let mut input = || {
                    let a = Wide::from_limbs([word() | 1, word(), word(), word(), 0, 0, 0, 0]);
                    a & (Wide::ONE.wrapping_shl(width).wrapping_sub(Wide::ONE))
                };
                let x = input();
                let y = input().wrapping_shr(shift) | Wide::ONE;
                let big = |z: Wide| BigUint::from_bytes_le(&z.to_le_bytes::<64>());
                let want = big(x).gcd(&big(y));
                assert_eq!(big(odd(x, y)), want);
                assert_eq!(big(odd(y, x)), want);
            }
        }
    }
}
