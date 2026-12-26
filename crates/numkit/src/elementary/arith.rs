//! Integer operations for the fixed-point workspace. Work only on live
//! limbs so that series evaluation also stays bounded in the const evaluator.

use super::{Int, Wide};

/// Zero-extend a coefficient.
#[expect(
    clippy::indexing_slicing,
    reason = "i is below L, checked to fit the workspace"
)]
pub(crate) const fn extend<const B: usize, const L: usize>(x: ruint::Uint<B, L>) -> Int {
    assert!(L <= 16);
    let mut a = [0; 16];
    let mut i = 0;
    while i < L {
        a[i] = x.as_limbs()[i];
        i += 1;
    }
    Int::from_limbs(a)
}

/// Narrow a significand after restoring its scale.
pub(crate) const fn narrow(x: Int) -> Wide {
    debug_assert!(x.bit_len() <= 512);
    let [a, b, c, d, e, f, g, h, ..] = x.into_limbs();
    Wide::from_limbs([a, b, c, d, e, f, g, h])
}

/// Single-limb integer.
pub(crate) const fn word(n: u64) -> Int {
    let mut a = [0; 16];
    a[0] = n;
    Int::from_limbs(a)
}

/// Compare magnitudes, most significant limb first.
#[expect(
    clippy::indexing_slicing,
    reason = "i counts down from the number of limbs before each access"
)]
pub(crate) const fn lt(a: Int, b: Int) -> bool {
    let mut i = 16;
    while i != 0 {
        i -= 1;
        if a.as_limbs()[i] != b.as_limbs()[i] {
            return a.as_limbs()[i] < b.as_limbs()[i];
        }
    }
    false
}

/// Schoolbook product modulo 2^1024. Each step is bounded by
/// (B-1)^2 + 2(B-1) = B^2-1 for B = 2^64.
#[expect(
    clippy::indexing_slicing,
    reason = "active lengths are at most 16 and the destination index is bounded separately"
)]
pub(crate) const fn product(a: Int, b: Int) -> Int {
    let m = a.bit_len().div_ceil(64);
    let n = b.bit_len().div_ceil(64);
    let mut out = [0; 16];
    let mut i = 0;
    while i < m {
        let x = a.as_limbs()[i] as u128;
        if x != 0 {
            let mut carry = 0;
            let mut j = 0;
            while j < n && i + j < 16 {
                let t = x * b.as_limbs()[j] as u128 + out[i + j] as u128 + carry;
                out[i + j] = t as u64;
                carry = t >> 64;
                j += 1;
            }
            if i + j < 16 {
                out[i + j] = carry as u64;
            }
        }
        i += 1;
    }
    Int::from_limbs(out)
}

/// Nonzero divisor. Use one native division per live quotient limb.
pub(crate) const fn div_rem(x: Int, y: Int) -> (Int, Int) {
    divide(x, y)
}

/// Divide by the workspace unit. Cancel the low two zero limbs first.
/// floor(floor(x/2^128)/5^128) = floor(x/10^128).
pub(crate) const fn rescale(x: Int) -> Int {
    const FIVE: Int = super::ONE.wrapping_shr(128);
    divide(x.wrapping_shr(128), FIVE).0
}

/// Series denominators always fit one limb.
pub(crate) const fn by_word(x: Int, d: u64) -> Int {
    divide(x, word(d)).0
}

/// The Gaussian tail uses a 14-limb numerator and a seven-limb
/// divisor on every iteration. Its quotient is at most 32 * 10^128,
/// so even the largest step needs only seven quotient words.
pub(super) const fn tail_quotient(x: Int, y: Int) -> Int {
    debug_assert!(x.bit_len().div_ceil(64) == 14 && y.bit_len().div_ceil(64) == 7);
    debug_assert!(x.bit_len() < y.bit_len() + 7 * 64);
    divide_words::<true>(x, y, 14, 7).0
}

/// Determine the active widths for unconstrained operands.
#[inline(always)]
const fn divide(x: Int, y: Int) -> (Int, Int) {
    divide_words::<false>(x, y, x.bit_len().div_ceil(64), y.bit_len().div_ceil(64))
}

/// Let the optimizer specialize the divisor width and elide unused remainders.
#[inline(always)]
#[expect(
    clippy::indexing_slicing,
    reason = "n <= m <= 16, n >= 2 in the long path and j+n <= m in the 17-limb dividend"
)]
const fn divide_words<const TAIL: bool>(x: Int, y: Int, m: usize, n: usize) -> (Int, Int) {
    assert!(n != 0);
    if m < n {
        return (Int::ZERO, x);
    }
    let mut q = [0; 16];
    if n == 1 {
        let d = y.as_limbs()[0] as u128;
        let mut r = 0;
        let mut i = m;
        while i > 0 {
            i -= 1;
            let t = (r << 64) | x.as_limbs()[i] as u128;
            q[i] = (t / d) as u64;
            r = t % d;
        }
        return (Int::from_limbs(q), word(r as u64));
    }

    // Knuth D. Normalize so the leading divisor limb is at least B/2.
    // Keep the extra dividend limb even when x uses the full workspace.
    let shift = n * 64 - y.bit_len();
    let v = y.wrapping_shl(shift).into_limbs();
    let mut u = [0u64; 17];
    let mut i = 0;
    let mut high = 0;
    while i < m {
        let t = (x.as_limbs()[i] as u128) << shift;
        u[i] = t as u64 | high;
        high = (t >> 64) as u64;
        i += 1;
    }
    u[m] = high;
    let d = v[n - 1] as u128;
    // Normalization preserves the quotient. For the tail the leading
    // remainder is already below the divisor, so skip the zero digit.
    let mut j = if TAIL { 7 } else { m - n + 1 };
    while j != 0 {
        j -= 1;
        let top = ((u[j + n] as u128) << 64) | u[j + n - 1] as u128;
        let mut digit = if u[j + n] == v[n - 1] {
            u64::MAX as u128
        } else {
            top / d
        };
        let mut r = top - digit * d;
        // Check the next limb. The remaining estimate is exact or one high.
        while r <= u64::MAX as u128 && digit * v[n - 2] as u128 > (r << 64) | u[j + n - 2] as u128 {
            digit -= 1;
            r += d;
        }
        let mut borrow = 0;
        i = 0;
        while i < n {
            let t = digit * v[i] as u128 + borrow;
            let (lo, under) = u[j + i].overflowing_sub(t as u64);
            u[j + i] = lo;
            borrow = (t >> 64) + under as u128;
            i += 1;
        }
        if (u[j + n] as u128) < borrow {
            digit -= 1;
            let mut carry = 0;
            i = 0;
            while i < n {
                let t = u[j + i] as u128 + v[i] as u128 + carry;
                u[j + i] = t as u64;
                carry = t >> 64;
                i += 1;
            }
        }
        q[j] = digit as u64;
    }
    let mut rem = [0; 16];
    i = 0;
    while i < n {
        rem[i] = u[i];
        i += 1;
    }
    (Int::from_limbs(q), Int::from_limbs(rem).wrapping_shr(shift))
}

/// Integer quotient, discarding the remainder.
pub(crate) const fn quotient(x: Int, y: Int) -> Int {
    div_rem(x, y).0
}

/// Exponentiation by squaring. Callers bound the integer power to fit.
pub(crate) const fn power(mut x: Int, mut n: u32) -> Int {
    let mut z = Int::ONE;
    while n != 0 {
        if n & 1 != 0 {
            z = product(z, x);
        }
        n >>= 1;
        if n != 0 {
            x = product(x, x);
        }
    }
    z
}

/// Newton iteration from an upper bound. An even shift retains 127
/// or 128 leading bits and gives at least 63 correct root bits at entry.
pub(crate) const fn isqrt(n: Int) -> Int {
    let shift = n.bit_len().saturating_sub(128).div_ceil(2);
    let [a, b, ..] = n.wrapping_shr(shift * 2).into_limbs();
    let head = (a as u128 | ((b as u128) << 64)).isqrt() as u64;
    if shift == 0 {
        return word(head);
    }
    let mut x = word(head).wrapping_add(Int::ONE).wrapping_shl(shift);
    loop {
        let next = x.wrapping_add(quotient(n, x)).wrapping_shr(1);
        if !lt(next, x) {
            return x;
        }
        x = next;
    }
}

#[cfg(test)]
mod tests {
    use super::{Int, by_word, div_rem, lt, product, rescale};
    use crate::elementary::constants::ONE;

    #[test]
    fn workspace_matches_ruint() {
        let mut seed = 0x55ed_8a18_5051_d2edu64;
        let mut random = |count: usize| {
            let mut limbs = [0; 16];
            for x in limbs.iter_mut().take(count) {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                *x = seed;
            }
            Int::from_limbs(limbs)
        };
        for m in 0..=16 {
            for n in 1..=16 {
                for shift in 0..64 {
                    let x = random(m);
                    let y = (random(n) >> shift as usize) | Int::ONE;
                    assert_eq!(lt(x, y), x < y);
                    assert_eq!(product(x, y), x * y);
                    assert_eq!(div_rem(x, y), x.div_rem(y));
                    assert_eq!(rescale(x), x / ONE);
                    assert_eq!(by_word(x, 37), x / Int::from(37));
                }
            }
        }
    }

    #[test]
    fn gaussian_widths() {
        let step = ONE * ONE;
        for factor in [8, 9, 10, 63, 64, 99_999] {
            let x = ONE * Int::from(factor);
            let mut d = x;
            for k in (1..=512).rev() {
                let numerator = step * Int::from(k);
                let twice = d.wrapping_shl(1);
                let q = super::tail_quotient(numerator, twice);
                assert_eq!(q, numerator / twice);
                d = x + q;
            }
        }
    }

    #[test]
    fn newton_boundaries() {
        for bits in 1..=1024 {
            let top = Int::ONE << (bits - 1) as usize;
            for n in [
                top - Int::ONE,
                top,
                top + Int::ONE,
                (top << 1usize) - Int::ONE,
            ] {
                let root = super::isqrt(n);
                assert!(root.checked_mul(root).is_some_and(|x| x <= n));
                let next = root + Int::ONE;
                assert!(next.checked_mul(next).is_none_or(|x| x > n));
            }
        }
    }

    #[test]
    fn quotient_correction() {
        // Equal leading limbs, trial digit one too high, and an add-back
        // when only the third divisor limb distinguishes x from y.
        for y in [
            Int::MAX,
            (Int::ONE << 191usize) + Int::ONE,
            ONE,
            Int::from(u64::MAX),
        ] {
            for x in [
                y - Int::ONE,
                y,
                y + Int::ONE,
                Int::MAX,
                (y << 64usize) - Int::ONE,
            ] {
                assert_eq!(div_rem(x, y), x.div_rem(y));
                assert_eq!(product(x, y), x * y);
            }
        }
    }
}
