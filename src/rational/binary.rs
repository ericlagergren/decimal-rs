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
        (x, y) = (apply(x, y, f, n), apply(x, y, s, n));
    }
    extend(cancel::gcd(x.0, y.0))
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

/// Evaluate (u*x+v*y)/2^n. Rows have opposite sign patterns. Preserve
/// the extra carry above bit 255 until the exact shift, even when the
/// final result fits in four words.
#[inline]
const fn apply(x: Pair, y: Pair, row: u64, n: u32) -> Pair {
    let l = row as i32 as i64;
    let r = ((row as i64) - l) >> 32;
    let (a, b, u, v) = if r > 0 {
        (y, x, r as u64, (-l) as u64)
    } else {
        (x, y, l as u64, (-r) as u64)
    };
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
    let hi = t as u64 as u128 | (h as u128) << 64;
    debug_assert!(h >= 0 && h >> (64 + n) == 0 && lo.trailing_zeros() >= n);
    (
        lo >> n | hi << (128 - n),
        hi >> n | ((h >> 64) as u128) << (128 - n),
    )
}

#[cfg(test)]
mod tests {
    use super::{Wide, odd, steps};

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
