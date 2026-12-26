//! Fixed-width integers as little-endian `[u64; N]`, for any N.
//!
//! Every function is a `const fn` with loops of constant length, so that
//! one source serves all widths and both evaluation modes. A product or an
//! aligned sum has 2N limbs, passed as a low and a high half.
//!
//! Forced inlining pays off only with optimization. Without it, every
//! temporary of an inlined function keeps a stack slot of its own, which
//! would take tens of kilobytes for each operation.
#![expect(
    clippy::indexing_slicing,
    reason = "loops visit exactly the limbs of each array, and table bounds are documented"
)]

mod align;
mod cuts;
mod decisions;
mod long_division;
mod nearest;
mod product;
mod steps;
mod sums;
mod tables;

pub(crate) use align::{accumulate, append, combine, multiply, sum};
#[cfg(feature = "alloc")]
pub(crate) use cuts::unscale;
pub(crate) use cuts::{
    Far, Reciprocal, TEN, cut18, digits, far, is_zero, less, mul_wide, powers, reciprocals, select,
    split, split_far, sub_pair, unshift,
};
pub(crate) use decisions::{increments, last_digit};
pub(crate) use long_division::{
    Divisor, Quotient, bits, divide, divide_by_word, divide_fixed_power, divide_power, divide_word,
    is_word, pair, shift_left, shift_right, unpair,
};
pub(crate) use nearest::{Limits, Rounded, nearest, round};
pub(crate) use product::{mul, mul_low};
use steps::two_by_one;
pub(crate) use steps::{add, double, inverse, inverse_pair, scale, sub, three_by_two, word};
pub(crate) use sums::{Total, quotient};
#[cfg(test)]
pub(crate) use tables::tables;
pub(crate) use tables::{Limbs, Tables};

/// A number as its sign, coefficient and exponent.
pub(crate) type Term<const N: usize> = (bool, [u64; N], i64);

/// Low and high halves of a 2N-limb integer.
pub(crate) type Pair<const N: usize> = ([u64; N], [u64; N]);

/// Odd divisors and their inverses modulo 2^64, for cuts of 1, 2, 4,
/// 8 and 16 decimal places. Multiplying by 5 cancels one inverse.
const FIVES: [(u64, u64); 5] = {
    let mut table = [(0, 0); 5];
    let (mut d, mut v) = (5u64, 0xcccc_cccc_cccc_cccdu64);
    let mut i = 0;
    while i < table.len() {
        assert!(d.wrapping_mul(v) == 1);
        table[i] = (d, v);
        d = d.wrapping_mul(d);
        v = v.wrapping_mul(v);
        i += 1;
    }
    table
};

/// An odd square is one modulo eight. Five Newton steps double
/// those three correct bits to at least 64.
pub(crate) const fn inverse_odd(d: u64) -> u64 {
    debug_assert!(d & 1 == 1);
    let mut v = d;
    let mut i = 0;
    while i < 5 {
        v = v.wrapping_mul(2u64.wrapping_sub(d.wrapping_mul(v)));
        i += 1;
    }
    v
}

/// Solve d*q = a modulo the full width, from low words to high.
/// The final carry is zero precisely when this is an integer quotient.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn quotient_odd<const N: usize>(a: [u64; N], d: u64, v: u64) -> ([u64; N], u64) {
    let (mut q, mut carry, mut i) = ([0; N], 0u64, 0);
    while i < N {
        let x = a[i].wrapping_sub(carry).wrapping_mul(v);
        q[i] = x;
        carry = ((x as u128 * d as u128 + carry as u128) >> 64) as u64;
        i += 1;
    }
    (q, carry)
}

/// Remove up to most trailing zeros, preserving a preferred exponent.
/// A successful largest cut can repeat. Each failed cut halves the step.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn strip_by_inverse<const N: usize>(
    mut q: [u64; N],
    most: i64,
) -> ([u64; N], i64) {
    // Nine quotients in ten have no zeros. Parity alone would send half of
    // them, unpredictably, into the loop.
    if most <= 0 || last_digit(&q) != 0 {
        return (q, 0);
    }
    // A rounded .NET quotient can be zero. Strip to the preferred scale.
    if is_zero(&q) {
        return (q, most);
    }
    let (mut zeros, mut i) = (0, FIVES.len());
    while i > 0 && zeros < most {
        i -= 1;
        let step = 1u32 << i;
        let (d, v) = FIVES[i];
        while (step as i64) <= most - zeros && q[0].trailing_zeros() >= step {
            let (z, 0) = quotient_odd(unshift(q, step), d, v) else {
                break;
            };
            zeros += step as i64;
            q = z;
            if i < FIVES.len() - 1 {
                break;
            }
        }
    }
    (q, zeros)
}

/// The low N limbs of a wide number.
pub(crate) const fn low_limbs<const N: usize>(a: [u64; 8]) -> [u64; N] {
    let (mut z, mut i) = ([0; N], 0);
    while i < N {
        z[i] = a[i];
        i += 1;
    }
    z
}

/// The inverse of [`low_limbs`].
pub(crate) const fn widen<const N: usize>(a: [u64; N]) -> [u64; 8] {
    let (mut z, mut i) = ([0; 8], 0);
    while i < N {
        z[i] = a[i];
        i += 1;
    }
    z
}

/// Root of a perfect square. The residues modulo 64 and 63 reject 95% of
/// the other numbers.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn square_root(m: u64) -> Option<u64> {
    const fn squares(modulus: u64) -> u64 {
        let (mut mask, mut i) = (0, 0);
        while i < modulus {
            mask |= 1 << (i * i % modulus);
            i += 1;
        }
        mask
    }
    if (const { squares(64) } >> (m % 64)) & 1 == 0 || (const { squares(63) } >> (m % 63)) & 1 == 0
    {
        return None;
    }
    if m == 0 {
        return Some(0);
    }
    // The estimate is exact on squares. Only 2^32 can wrap when
    // squared, and zero was handled above.
    let q = short_root(m);
    if q.wrapping_mul(q) == m {
        Some(q)
    } else {
        None
    }
}

/// Square root of a positive word, rounded down or one greater.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn short_root(m: u64) -> u64 {
    let shift = m.leading_zeros() & !1;
    root_word(m << shift) >> (shift / 2)
}

/// Eight-bit roots, indexed by the top byte of a 16-bit number of at least
/// 2^14.
const ROOTS: [u8; 192] = {
    let mut t = [0; 192];
    let mut i = 0;
    while i < 192 {
        t[i] = ((i as u32 + 64) << 8 | 255).isqrt() as u8;
        i += 1;
    }
    t
};

/// Approximate the square root of a number of at least 2^62 to
/// within one. Each step doubles the number of bits. If the scaled
/// estimate a differs from the true root x by less than B, and
/// a >= B²/2, the Newton step overshoots by (a-x)²/(2a) < 1.
/// Rounding down therefore leaves an error strictly below one.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn root_word(high: u64) -> u64 {
    let top = (high >> 32) as u32;
    let s = ROOTS[(high >> 56) as usize - 64] as u32;
    let s = (s << 7) + (top >> 9) / s;
    let s = s as u64;
    (s << 15) + (high >> 17) / s
}

/// Square root and remainder of a number of at least 2^126.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn root_pair(m: u128) -> (u64, u128) {
    let (high, low) = ((m >> 64) as u64, m as u64);
    let s = root_word(high);
    let s = s - (s as u128 * s as u128 > high as u128) as u64;
    // Divide the remainder and half of the lower word by 2 s.
    let u = (high - s * s) << 31 | low >> 33;
    let (q, left) = (u / s, u % s);
    let square = q as u128 * q as u128;
    let mut root = ((s as u128) << 32) + q as u128;
    let mut rem = (left as u128) << 33 | (low & ((1 << 33) - 1)) as u128;
    let below = rem < square;
    rem = rem.wrapping_sub(square);
    if below {
        root -= 1;
        rem = rem.wrapping_add(2 * root + 1);
    }
    (root as u64, rem)
}

/// Root and remainder of a positive radicand scaled to 2P or 2P-1
/// decimal digits. The interchange widths leave at least three spare
/// bits in the root. Except for decimal32 the high half is nonzero.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn decimal_root<const N: usize>((lo, hi): Pair<N>) -> Pair<N> {
    let mut q = if N == 1 && hi[0] == 0 {
        word(short_root(lo[0]))
    } else if N == 1 {
        // Start just below the root so the difference fits in 34 bits.
        // With B = 2^32, 0 <= sqrt(n) - sB < 2B and s >= B/2 - 1.
        // The Newton step thus overshoots by less than 8. Compute half
        // of it so the division fits in a word, then undo the scaling.
        let shift = hi[0].leading_zeros() & !1;
        let n = ((hi[0] as u128) << 64 | lo[0] as u128) << shift;
        let high = (n >> 64) as u64;
        let s = root_word(high) - 1;
        let u = (high - s * s) << 30 | (n as u64) >> 34;
        word(((s << 31) + u / s) >> (shift / 2 - 1))
    } else {
        let shift = (64 * N as u32 - bits(&hi)) & !1;
        root_digits(lo, hi, shift, true)
    };
    // The estimate is exact or one too high. In either case |m - q²|
    // fits in the signed low half. Decrementing q adds 2(q-1)+1.
    let mut rem = sub(lo, mul_low(q, q), false).0;
    let over = rem[N - 1] >> 63 != 0;
    q = sub(q, [0; N], over).0;
    if over {
        rem = add(rem, double(q, true).0, false).0;
    }
    (q, rem)
}

/// Integer square root of a positive number of 2N limbs, rounded down.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn root<const N: usize>((lo, hi): Pair<N>) -> [u64; N] {
    let half = 64 * N as u32;
    let len = if is_zero(&hi) {
        bits(&lo)
    } else {
        half + bits(&hi)
    };
    // An even shift halves in the root.
    root_digits(lo, hi, (2 * half - len) & !1, false)
}

/// Long division whose divisor is twice the root so far. The square
/// of each digit is subtracted after the digit is known. With at least
/// three spare bits we can leave the last digit correction to the caller.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn root_digits<const N: usize>(
    lo: [u64; N],
    hi: [u64; N],
    shift: u32,
    estimate: bool,
) -> [u64; N] {
    let half = 64 * N as u32;
    let (lo, hi) = if !estimate && shift >= half {
        ([0; N], shift_left(lo, shift - half))
    } else if !estimate && shift == 0 {
        (lo, hi)
    } else {
        let carried = shift_right(lo, hi, half - shift);
        (shift_left(lo, shift), carried)
    };
    let second = if N == 1 { lo[0] } else { hi[N - 2] };
    let head = (hi[N - 1] as u128) << 64 | second as u128;
    let (first, r) = root_pair(head);
    // The leading k limbs of the root and its remainder fill the tops of
    // both arrays. The remainder has one more bit.
    let (mut s, mut rem, mut over) = ([0; N], [0; N], r >> 64 != 0);
    (s[N - 1], rem[N - 1]) = (first, r as u64);
    if N == 1 {
        return shift_right(s, [0; N], shift / 2);
    }
    let (mut v, mut k) = (0, 1);
    while k < N {
        let base = N - k;
        let (i1, i0) = (2 * base - 1, 2 * base - 2);
        let n1 = if i1 >= N { hi[i1 - N] } else { lo[i1] };
        let n0 = if i0 >= N { hi[i0 - N] } else { lo[i0] };
        // Divide half of the remainder and one more limb by the root. The
        // half is h followed by low.
        let (mut h, mut i) = ([0; N], base);
        while i < N {
            let above = if i + 1 < N { rem[i + 1] } else { over as u64 };
            h[i] = rem[i] >> 1 | above << 63;
            i += 1;
        }
        let low = n1 >> 1 | rem[base] << 63;
        // Equal leading limbs select the largest digit.
        let (mut q, mut z, mut extra) = (u64::MAX, [0; N], false);
        if k == 1 || (estimate && base == 1) {
            let next = if k == 1 { low } else { h[N - 2] };
            if h[N - 1] < first {
                (q, z[N - 1]) = if cfg!(target_arch = "x86_64") {
                    divide_word(next, h[N - 1], first)
                } else {
                    two_by_one(h[N - 1], next, first, inverse(first))
                };
            } else {
                (z[N - 1], extra) = low.overflowing_add(first);
            }
            if estimate && base == 1 {
                // For radix B = 2^64, dropping the digit square
                // overestimates the digit by < 1 (root prefix >= B/2).
                // Keeping only the leading divisor word adds < 2 more:
                // that word is >= B/2 and the digit is < B. Shifting
                // back therefore leaves at most one unit of excess.
                s[0] = q;
                break;
            }
        } else {
            let d = (s[N - 1] as u128) << 64 | s[N - 2] as u128;
            if k == 2 {
                v = inverse_pair(d);
            }
            let u = (h[N - 1] as u128) << 64 | h[N - 2] as u128;
            let third = if k > 2 { h[N - 3] } else { low };
            let r;
            if u < d {
                (q, r) = three_by_two(u, third, d, v);
            } else {
                (r, extra) = d.overflowing_add(third as u128);
            }
            let (mut borrow, mut i) = (0u64, base);
            while i + 2 < N {
                let limb = if i == base { low } else { h[i - 1] };
                let t = q as u128 * s[i] as u128 + borrow as u128;
                let (x, b) = limb.overflowing_sub(t as u64);
                z[i] = x;
                borrow = (t >> 64) as u64 + b as u64;
                i += 1;
            }
            let (r, under) = r.overflowing_sub(borrow as u128);
            z[N - 2] = r as u64;
            z[N - 1] = (r >> 64) as u64;
            if under && !extra {
                q -= 1;
                // Both numbers are zero below the base.
                z = add(z, s, false).0;
            }
            extra &= !under;
        }
        // Double what is left, append the halved bit and the last limb, and
        // subtract the square of the digit.
        let (mut next, carry) = double(z, false);
        next[base] |= n1 & 1;
        next[base - 1] = n0;
        let (square, mut b) = (q as u128 * q as u128, [0; N]);
        b[base - 1] = square as u64;
        b[base] = (square >> 64) as u64;
        let (mut next, borrow) = sub(next, b, false);
        let mut top = carry as i32 + 2 * extra as i32 - borrow as i32;
        s[base - 1] = q;
        while top < 0 {
            // Take one from the root s and add 2 s + 1.
            let mut one = [0; N];
            one[base - 1] = 1;
            s = sub(s, one, false).0;
            let (mut step, high) = double(s, false);
            step[base - 1] |= 1;
            let (sum, carry) = add(next, step, false);
            next = sum;
            top += high as i32 + carry as i32;
        }
        (rem, over) = (next, top != 0);
        k += 1;
    }
    shift_right(s, [0; N], shift / 2)
}

/// Split off the low 36 digits.
pub(crate) const fn split_half(m: [u64; 4]) -> ([u64; 4], u128) {
    const HALF: &Divisor<4> = &<Limbs as Tables<4>>::DIVISORS[36];
    let (q, rem) = divide_power((m, [0; 4]), HALF);
    (q, pair(unshift(rem, HALF.shift)))
}

#[cfg(test)]
mod tests;

/// The digit count decides how many digits a rounded result drops.
#[cfg(kani)]
mod proofs {
    use super::{digits, powers};

    /// Compare from the most significant limb, independently of `less`.
    fn at_least<const N: usize>(a: &([u64; N], [u64; N]), b: &([u64; N], [u64; N])) -> bool {
        for i in (0..2 * N).rev() {
            let (x, y) = if i < N {
                (a.0[i], b.0[i])
            } else {
                (a.1[i - N], b.1[i - N])
            };
            if x != y {
                return x > y;
            }
        }
        true
    }

    /// Every magnitude below 10^(COUNT - 1) has the counted decimal length,
    /// with no digits for zero.
    fn check<const N: usize, const COUNT: usize>(powers: &[([u64; N], [u64; N]); COUNT]) {
        let m = (kani::any(), kani::any());
        kani::assume(!at_least(&m, &powers[COUNT - 1]));
        let n = digits(m, powers);
        assert!(n < COUNT && !at_least(&m, &powers[n]));
        assert!(n == 0 || at_least(&m, &powers[n - 1]));
    }

    /// Through decimal64, whose products have at most 32 digits.
    #[kani::proof]
    #[kani::unwind(3)]
    fn digits_in_two_limbs() {
        const POWERS: [([u64; 1], [u64; 1]); 36] = powers();
        check(&POWERS);
    }

    /// Through decimal128, whose products have at most 68 digits.
    #[kani::proof]
    #[kani::unwind(5)]
    fn digits_in_four_limbs() {
        const POWERS: [([u64; 2], [u64; 2]); 72] = powers();
        check(&POWERS);
    }

    /// Through decimal256, whose products have at most 140 digits.
    #[kani::proof]
    #[kani::unwind(9)]
    fn digits_in_eight_limbs() {
        const POWERS: [([u64; 4], [u64; 4]); 144] = powers();
        check(&POWERS);
    }
}
