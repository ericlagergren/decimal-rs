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

use core::cmp::Ordering;

mod long_division;
mod product;
mod steps;
mod sums;

pub(crate) use long_division::{
    Divisor, Quotient, bits, divide, divide_by_word, divide_fixed_power, divide_power, divide_word,
    is_word, pair, shift_left, shift_right, unpair,
};
pub(crate) use product::{mul, mul_low};
use steps::two_by_one;
pub(crate) use steps::{add, inverse, inverse_pair, scale, sub, three_by_two, word};
pub(crate) use sums::{Total, quotient};

use crate::Rounding;

/// Powers of ten in one word.
pub(crate) const TEN: [u64; 20] = {
    let mut table = [1; 20];
    let mut i = 1;
    while i < 20 {
        table[i] = table[i - 1] * 10;
        i += 1;
    }
    table
};

/// A number as its sign, coefficient and exponent.
pub(crate) type Term<const N: usize> = (bool, [u64; N], i64);

/// Low and high halves of a 2N-limb integer.
pub(crate) type Pair<const N: usize> = ([u64; N], [u64; N]);

/// Tables that every type with the same limb count shares.
pub(crate) trait Tables<const N: usize> {
    /// All powers of ten below 2^(128 N).
    const TEN: &'static [Pair<N>];
    /// All powers of ten below 2^(64 N), prepared for division.
    const DIVISORS: &'static [Divisor<N>];
}

/// Implements [`Tables`].
pub(crate) struct Limbs;

/// Declare the tables of one limb count. The compiler rejects a table that
/// is too long, and an assertion one that is too short.
macro_rules! tables {
    ($n:literal, $powers:literal, $divisors:literal) => {
        impl $crate::limbs::Tables<$n> for $crate::limbs::Limbs {
            const TEN: &'static [$crate::limbs::Pair<$n>] = &{
                const TABLE: [$crate::limbs::Pair<$n>; $powers] = $crate::limbs::powers();
                assert!($crate::limbs::scale(TABLE[$powers - 1].1, 10, 9).1 != 0);
                TABLE
            };
            const DIVISORS: &'static [$crate::limbs::Divisor<$n>] =
                &$crate::limbs::Divisor::table::<$divisors>();
        }
    };
}
#[cfg(test)]
pub(crate) use tables;
tables!(1, 39, 20);
tables!(2, 78, 39);
tables!(4, 155, 78);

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

/// Whether all limbs are zero.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn is_zero<const N: usize>(a: &[u64; N]) -> bool {
    let (mut any, mut i) = (0, 0);
    while i < N {
        any |= a[i];
        i += 1;
    }
    any == 0
}

/// Complement every limb if the flag is set.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn flip<const N: usize>(a: [u64; N], flag: bool) -> [u64; N] {
    let (mask, mut z, mut i) = (0u64.wrapping_sub(flag as u64), a, 0);
    while i < N {
        z[i] ^= mask;
        i += 1;
    }
    z
}

/// Choose without a branch.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn select<const N: usize>(first: bool, a: [u64; N], b: [u64; N]) -> [u64; N] {
    let (mask, mut z, mut i) = (0u64.wrapping_sub(first as u64), [0; N], 0);
    while i < N {
        z[i] = (a[i] & mask) | (b[i] & !mask);
        i += 1;
    }
    z
}

/// Double, shifting in a low bit. Also return the bit shifted out.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn double<const N: usize>(a: [u64; N], low: bool) -> ([u64; N], bool) {
    let (mut z, mut c, mut i) = ([0; N], low as u64, 0);
    while i < N {
        z[i] = a[i] << 1 | c;
        c = a[i] >> 63;
        i += 1;
    }
    (z, c != 0)
}

/// Last decimal digit from its residues modulo two and five. The radix
/// 2^64 is one modulo five.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn last_digit<const N: usize>(a: &[u64; N]) -> u8 {
    // Fold the limbs with an end-around carry, then divide once.
    let (mut sum, mut c, mut i) = (a[0], false, 1);
    while i < N {
        let (s, x) = sum.overflowing_add(a[i]);
        let (s, y) = s.overflowing_add(c as u64);
        sum = s;
        c = x | y;
        i += 1;
    }
    let five = (sum % 5) as u8 + c as u8;
    let five = if five >= 5 { five - 5 } else { five };
    if five % 2 == (a[0] % 2) as u8 {
        five
    } else {
        five + 5
    }
}

/// Whether an inexact quotient rounds away from zero. The discarded part is
/// below half a unit, half a unit or above it.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn increments<const N: usize>(
    neg: bool,
    q: &[u64; N],
    below: bool,
    tie: bool,
    r: Rounding,
) -> bool {
    match r {
        Rounding::HalfEven => return (!below & !tie) | (tie & (q[0] & 1 == 1)),
        Rounding::HalfUp => return !below,
        Rounding::HalfDown => return !below & !tie,
        _ => {}
    }
    let half = if below {
        Ordering::Less
    } else if tie {
        Ordering::Equal
    } else {
        Ordering::Greater
    };
    r.increment(neg, last_digit(q), half)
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

/// Shift right by less than 64 N bits.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn unshift<const N: usize>(a: [u64; N], shift: u32) -> [u64; N] {
    shift_right(a, [0; N], shift)
}

/// Low 2N limbs of the product with a 2N-limb value.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn mul_wide<const N: usize>(
    a: [u64; N],
    b: &([u64; N], [u64; N]),
) -> ([u64; N], [u64; N]) {
    let (lo, hi) = mul(a, b.0);
    (lo, add(hi, mul_low(a, b.1), false).0)
}

/// Difference and borrow of 2N-limb values.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn sub_pair<const N: usize>(
    a: ([u64; N], [u64; N]),
    b: &([u64; N], [u64; N]),
) -> (([u64; N], [u64; N]), bool) {
    let (lo, c) = sub(a.0, b.0, false);
    let (hi, c) = sub(a.1, b.1, c);
    ((lo, hi), c)
}

/// Add b to or subtract it from a, as 2N-limb magnitudes. Return the
/// magnitude of the result and whether it was negative. With one limb both
/// operands must stay below 2^126.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn accumulate<const N: usize>(
    (lo, hi): ([u64; N], [u64; N]),
    b: ([u64; N], [u64; N]),
    subtract: bool,
) -> ([u64; N], [u64; N], bool) {
    if N == 1 {
        // One signed word avoids the carries between limbs.
        let x = lo[0] as i128 | (hi[0] as i128) << 64;
        let y = b.0[0] as i128 | (b.1[0] as i128) << 64;
        let z = x + if subtract { -y } else { y };
        let m = z.unsigned_abs();
        return (word(m as u64), word((m >> 64) as u64), z < 0);
    }
    let (lo, c) = add(lo, flip(b.0, subtract), subtract);
    let (hi, c) = add(hi, flip(b.1, subtract), c);
    // A subtraction without a carry is a negative number in two's complement.
    let negative = subtract && !c;
    let (lo, c) = add(flip(lo, negative), [0; N], negative);
    let (hi, _) = add(flip(hi, negative), [0; N], c);
    (lo, hi, negative)
}

/// Compare two 2N-limb values.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn less<const N: usize>(
    a: ([u64; N], [u64; N]),
    b: &([u64; N], [u64; N]),
) -> bool {
    sub(a.1, b.1, sub(a.0, b.0, false).1).1
}

/// A power of ten d = 10^k with its reciprocal.
///
/// Let s = floor(log2(d)) and c = floor(2^(64 N + s) / d). For M < d × 10^p,
/// let n = floor(M / 2^s) and q = floor(n c / 2^(64 N)). Both truncations
/// round down, and the error before the last one is below
/// 2^s / d + 2 × 10^p / 2^(64 N) < 1, which [`reciprocals`] checks. The
/// quotient is therefore exact or one low, with a residual below 2 d. That
/// fits in N limbs, so that its low limbs alone correct both.
#[derive(Clone, Copy)]
pub(crate) struct Reciprocal<const N: usize> {
    /// 10^k.
    pub(crate) divisor: [u64; N],
    /// The multiplier c.
    factor: [u64; N],
    /// The shift s.
    shift: u32,
}

/// The multiplier and shift of a [`Reciprocal`] whose divisor can need 2N
/// limbs. The same bounds hold, and the residual is taken modulo 2^(128 N).
#[derive(Clone, Copy)]
pub(crate) struct Far<const N: usize> {
    /// The multiplier c.
    factor: [u64; N],
    /// The shift s, which can exceed 64 N.
    shift: u32,
}

/// Quotient and remainder of a value and one word, with an incoming
/// remainder.
pub(crate) const fn unscale<const N: usize>(a: [u64; N], d: u64, rem: u64) -> ([u64; N], u64) {
    let (mut z, mut rem, mut i) = ([0; N], rem, N);
    while i > 0 {
        i -= 1;
        let t = (rem as u128) << 64 | a[i] as u128;
        z[i] = (t / d as u128) as u64;
        rem = (t % d as u128) as u64;
    }
    (z, rem)
}

/// Split off the low 18 digits of the leading `len` limbs in place, with a
/// reciprocal known at compile time.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn cut18<const N: usize>(a: &mut [u64; N], len: usize) -> u64 {
    const D: u64 = 1_000_000_000_000_000_000 << 4;
    const V: u64 = inverse(D);
    let mut i = len;
    let mut rem = if len == 0 { 0 } else { a[len - 1] >> 60 };
    while i > 0 {
        i -= 1;
        let low = a[i] << 4 | if i > 0 { a[i - 1] >> 60 } else { 0 };
        (a[i], rem) = two_by_one(rem, low, D, V);
    }
    rem >> 4
}

/// Compute floor(2^(64 N + shift) / 10^k), which must fit in N limbs. The
/// floor of a quotient of floors is the floor of the whole quotient.
const fn invert<const N: usize>(shift: u32, k: usize) -> [u64; N] {
    let mut a = [[0; N]; 3];
    let at = (shift / 64) as usize;
    a[1 + at / N][at % N] = 1 << (shift % 64);
    let mut left = k;
    while left > 0 {
        let step = if left > 19 { 19 } else { left };
        let d = TEN[step];
        let (hi, rem) = unscale(a[2], d, 0);
        let (mid, rem) = unscale(a[1], d, rem);
        let (lo, _) = unscale(a[0], d, rem);
        a = [lo, mid, hi];
        left -= step;
    }
    assert!(is_zero(&a[1]) && is_zero(&a[2]));
    a[0]
}

/// Multipliers for 10^first and the powers after it, with quotients
/// below 10^p.
pub(crate) const fn far<const N: usize, const COUNT: usize>(
    p: usize,
    first: usize,
    powers: &[([u64; N], [u64; N])],
) -> [Far<N>; COUNT] {
    let half = 64 * N as u32;
    let mut t = [Far {
        factor: [0; N],
        shift: 0,
    }; COUNT];
    let mut k = 0;
    while k < COUNT {
        let d = &powers[first + k];
        // The largest power of two below the divisor.
        let shift = if is_zero(&d.1) {
            bits(&d.0) - 1
        } else {
            half + bits(&d.1) - 1
        };
        // Doubled remainders must fit.
        assert!(shift + 2 < 2 * half);
        // The truncated dividend loses 2^s / d, and the truncated factor
        // less than 2 × 10^p / 2^(64 N). Their sum must not exceed one for
        // the quotient to be at most one low. Compare in units of
        // 2^(s - 63).
        let (mut top, mut i) = (0u64, 0);
        while i < 64 && i <= shift {
            let at = shift - i;
            let limb = (at / 64) as usize;
            let x = if limb < N { d.0[limb] } else { d.1[limb - N] };
            top |= ((x >> (at % 64)) & 1) << (63 - i);
            i += 1;
        }
        assert!(top - (1 << 63) > 2 * (powers[p].0[N - 1] + 1));
        let factor = invert(shift, first + k);
        t[k] = Far { factor, shift };
        k += 1;
    }
    t
}

/// Quotient below 10^p and 2N-limb remainder.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn split_far<const N: usize>(
    m: ([u64; N], [u64; N]),
    t: &Far<N>,
    divisor: &([u64; N], [u64; N]),
) -> ([u64; N], ([u64; N], [u64; N])) {
    let half = 64 * N as u32;
    // Move a whole half first, which leaves a shift below 64 N.
    let (lo, hi) = if t.shift >= half { (m.1, [0; N]) } else { m };
    let (_, q) = mul(shift_right(lo, hi, t.shift % half), t.factor);
    let (rem, _) = sub_pair(m, &mul_wide(q, divisor));
    let (fixed, low) = sub_pair(rem, divisor);
    let q = add(q, [0; N], !low).0;
    (q, if low { rem } else { fixed })
}

/// Consecutive powers of ten, starting with one.
pub(crate) const fn powers<const N: usize, const COUNT: usize>() -> [([u64; N], [u64; N]); COUNT] {
    let mut t = [(word(1), [0; N]); COUNT];
    let mut i = 1;
    while i < COUNT {
        let (lo, c) = scale(t[i - 1].0, 10, 0);
        let (hi, c) = scale(t[i - 1].1, 10, c);
        assert!(c == 0);
        t[i] = (lo, hi);
        i += 1;
    }
    t
}

/// Reciprocals of consecutive powers for quotients of at most p digits.
/// The first entry is a placeholder, because a cut always drops a digit.
pub(crate) const fn reciprocals<const N: usize, const COUNT: usize>(
    p: usize,
) -> [Reciprocal<N>; COUNT] {
    let mut t = [Reciprocal {
        divisor: word(1),
        factor: [0; N],
        shift: 0,
    }; COUNT];
    let (mut d, mut limit) = (word::<N>(1), word::<N>(1));
    let mut i = 0;
    while i < p {
        limit = scale(limit, 10, 0).0;
        i += 1;
    }
    // The second error term, 2 × 10^p / 2^(64 N), is below 1/500.
    assert!(bits(&scale(limit, 1000, 0).0) <= 64 * N as u32 && scale(limit, 1000, 0).1 == 0);
    let mut k = 1;
    while k < COUNT {
        d = scale(d, 10, 0).0;
        let shift = bits(&d) - 1;
        // The residual before correction is below 2 d.
        assert!(shift + 1 < 64 * N as u32);
        let mut bit = [0; N];
        bit[(shift / 64) as usize] = 1 << (shift % 64);
        // The first term, 2^s / d, is at most 499/500.
        let (small, large) = (scale(bit, 500, 0), scale(d, 499, 0));
        assert!(small.1 < large.1 || (small.1 == large.1 && !sub(large.0, small.0, false).1));
        t[k] = Reciprocal {
            divisor: d,
            factor: invert(shift, k),
            shift,
        };
        k += 1;
    }
    t
}

/// Quotient and remainder. The quotient must be below 10^p.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn split<const N: usize>(
    (lo, hi): ([u64; N], [u64; N]),
    t: &Reciprocal<N>,
) -> ([u64; N], [u64; N]) {
    let (_, q) = mul(shift_right(lo, hi, t.shift), t.factor);
    let (rem, _) = sub(lo, mul_low(q, t.divisor), false);
    let (fixed, low) = sub(rem, t.divisor, false);
    (add(q, [0; N], !low).0, select(low, rem, fixed))
}

/// Decimal digits of a nonzero 2N-limb value, given consecutive powers.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn digits<const N: usize>(
    a: ([u64; N], [u64; N]),
    powers: &[([u64; N], [u64; N])],
) -> usize {
    let n = if is_zero(&a.1) {
        bits(&a.0)
    } else {
        64 * N as u32 + bits(&a.1)
    };
    // 1233/4096 underestimates log10(2) by less than 5e-6. Up to 1024 bits
    // the estimate is the digit count or one less.
    let k = ((n * 1233) >> 12) as usize;
    k + !less(a, &powers[k]) as usize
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
    let q = m.isqrt();
    if q * q == m { Some(q) } else { None }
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

/// Square root and remainder of a number of at least 2^126. The remainder
/// can need 65 bits.
///
/// Each step doubles the bits of the root with one short division. If s is
/// within one of the root of the leading half, the next estimate is the root
/// or one more.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn root_pair(m: u128) -> (u64, u128) {
    let (high, low) = ((m >> 64) as u64, m as u64);
    let top = (high >> 32) as u32;
    let s = ROOTS[(high >> 56) as usize - 64] as u32;
    let s = (s << 7) + (top >> 9) / s;
    let s = (s - (s as u64 * s as u64 > top as u64) as u32) as u64;
    let s = (s << 15) + (high >> 17) / s;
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

/// Integer square root of a positive number of 2N limbs, rounded down.
///
/// This is long division whose divisor is twice the root so far. The square
/// of each digit is subtracted after the digit is known.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn root<const N: usize>((lo, hi): ([u64; N], [u64; N])) -> [u64; N] {
    let half = 64 * N as u32;
    let len = if is_zero(&hi) {
        bits(&lo)
    } else {
        half + bits(&hi)
    };
    // An even shift halves in the root.
    let shift = (2 * half - len) & !1;
    let (lo, hi) = if shift >= half {
        ([0; N], shift_left(lo, shift - half))
    } else if shift == 0 {
        (lo, hi)
    } else {
        let carried = shift_right(lo, hi, half - shift);
        (shift_left(lo, shift), carried)
    };
    let second = if N == 1 { lo[0] } else { hi[N - 2] };
    let (first, r) = root_pair((hi[N - 1] as u128) << 64 | second as u128);
    // The leading k limbs of the root and its remainder fill the tops of
    // both arrays. The remainder has one more bit.
    let (mut s, mut rem, mut over) = ([0; N], [0; N], r >> 64 != 0);
    (s[N - 1], rem[N - 1]) = (first, r as u64);
    if N == 1 {
        return shift_right(s, [0; N], shift / 2);
    }
    let (mut v, mut k) = (inverse(first), 1);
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
        if k == 1 {
            if h[N - 1] < first {
                (q, z[N - 1]) = two_by_one(h[N - 1], low, first, v);
            } else {
                (z[N - 1], extra) = low.overflowing_add(first);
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
