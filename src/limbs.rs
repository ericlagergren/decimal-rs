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

/// Whether the value fits one word.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn is_word<const N: usize>(a: &[u64; N]) -> bool {
    let (mut any, mut i) = (0, 1);
    while i < N {
        any |= a[i];
        i += 1;
    }
    any == 0
}

/// Widen one word.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn word<const N: usize>(x: u64) -> [u64; N] {
    let mut z = [0; N];
    z[0] = x;
    z
}

/// Sum and carry.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn add<const N: usize>(a: [u64; N], b: [u64; N], carry: bool) -> ([u64; N], bool) {
    let (mut z, mut c, mut i) = ([0; N], carry, 0);
    while i < N {
        let (s, x) = a[i].overflowing_add(b[i]);
        let (s, y) = s.overflowing_add(c as u64);
        z[i] = s;
        c = x | y;
        i += 1;
    }
    (z, c)
}

/// Difference and borrow. The borrow alone is the comparison a < b.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn sub<const N: usize>(
    a: [u64; N],
    b: [u64; N],
    borrow: bool,
) -> ([u64; N], bool) {
    let (mut z, mut c, mut i) = ([0; N], borrow, 0);
    while i < N {
        let (s, x) = a[i].overflowing_sub(b[i]);
        let (s, y) = s.overflowing_sub(c as u64);
        z[i] = s;
        c = x | y;
        i += 1;
    }
    (z, c)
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

/// Position of the highest set bit plus one.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn bits<const N: usize>(a: &[u64; N]) -> u32 {
    let mut i = N;
    while i > 0 {
        i -= 1;
        if a[i] != 0 {
            return 64 * i as u32 + 64 - a[i].leading_zeros();
        }
    }
    0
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

/// Compute a × d + c, and the limb carried out.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn scale<const N: usize>(a: [u64; N], d: u64, c: u64) -> ([u64; N], u64) {
    let (mut z, mut c, mut i) = ([0; N], c, 0);
    while i < N {
        let t = a[i] as u128 * d as u128 + c as u128;
        z[i] = t as u64;
        c = (t >> 64) as u64;
        i += 1;
    }
    (z, c)
}

/// Exact product.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn mul<const N: usize>(a: [u64; N], b: [u64; N]) -> ([u64; N], [u64; N]) {
    let (mut lo, mut hi) = ([0; N], [0; N]);
    let mut i = 0;
    while i < N {
        let (mut c, mut j) = (0u64, 0);
        while j < N {
            let k = i + j;
            let old = if k < N { lo[k] } else { hi[k - N] };
            let t = a[j] as u128 * b[i] as u128 + old as u128 + c as u128;
            if k < N {
                lo[k] = t as u64;
            } else {
                hi[k - N] = t as u64;
            }
            c = (t >> 64) as u64;
            j += 1;
        }
        hi[i] = c;
        i += 1;
    }
    (lo, hi)
}

/// Product modulo 2^(64 N).
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn mul_low<const N: usize>(a: [u64; N], b: [u64; N]) -> [u64; N] {
    let (mut z, mut i) = ([0; N], 0);
    while i < N {
        let (mut c, mut j) = (0u64, 0);
        while i + j < N {
            let t = a[j] as u128 * b[i] as u128 + z[i + j] as u128 + c as u128;
            z[i + j] = t as u64;
            c = (t >> 64) as u64;
            j += 1;
        }
        i += 1;
    }
    z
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

/// Two limbs as a machine integer.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn pair<const N: usize>(a: [u64; N]) -> u128 {
    (a[1] as u128) << 64 | a[0] as u128
}

/// Split a machine integer into two limbs.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn unpair<const N: usize>(x: u128) -> [u64; N] {
    let mut z = word(x as u64);
    z[1] = (x >> 64) as u64;
    z
}

/// Shift right by less than 64 N bits.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn unshift<const N: usize>(a: [u64; N], shift: u32) -> [u64; N] {
    shift_right(a, [0; N], shift)
}

/// Low N limbs of a shifted 2N-limb value, for a shift below 64 N.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn shift_right<const N: usize>(
    lo: [u64; N],
    hi: [u64; N],
    shift: u32,
) -> [u64; N] {
    if N == 2 {
        // A limb index that depends on the shift would go through memory.
        let above = (pair(hi) << 1) << (127 - shift);
        return unpair(pair(lo) >> shift | above);
    }
    // With one limb every shift is below 64.
    let skip = if N == 1 { 0 } else { (shift / 64) as usize };
    let s = shift % 64;
    let (mut z, mut i) = ([0; N], 0);
    while i < N {
        let k = i + skip;
        let a = if k < N { lo[k] } else { hi[k - N] };
        let b = if k + 1 < N {
            lo[k + 1]
        } else if k + 1 < 2 * N {
            hi[k + 1 - N]
        } else {
            0
        };
        z[i] = (a >> s) | ((b << 1) << (63 - s));
        i += 1;
    }
    z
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

/// Shift left by less than one word, dropping the bits shifted out. Also
/// take the low bits from the word below.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn shift_left_bits<const N: usize>(a: [u64; N], below: u64, s: u32) -> [u64; N] {
    let (mut z, mut low, mut i) = ([0; N], below, 0);
    while i < N {
        // Two shifts, since the first count can be 64 in one step.
        z[i] = (a[i] << s) | ((low >> 1) >> (63 - s));
        low = a[i];
        i += 1;
    }
    z
}

/// Shift left by less than 64 N bits.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn shift_left<const N: usize>(a: [u64; N], shift: u32) -> [u64; N] {
    if N == 2 {
        return unpair(pair(a) << shift);
    }
    // With one limb every shift is below 64.
    let skip = if N == 1 { 0 } else { (shift / 64) as usize };
    let (mut z, mut i) = ([0; N], N);
    while i > skip {
        i -= 1;
        z[i] = a[i - skip];
    }
    shift_left_bits(z, 0, shift % 64)
}

/// First approximations of [`inverse`], indexed by the top nine bits.
const SEED: [u16; 256] = {
    let mut t = [0; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = (0x7fd00 / (256 + i as u32)) as u16;
        i += 1;
    }
    t
};

/// Compute floor((2^128 - 1) / d) - 2^64 for a divisor with its top bit
/// set. See Möller and Granlund, Improved division by invariant integers,
/// algorithm 2.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn inverse(d: u64) -> u64 {
    let odd = d & 1;
    let v0 = SEED[(d >> 55) as usize - 256] as u64;
    let d40 = (d >> 24) + 1;
    let d63 = (d >> 1) + odd;
    let v1 = (v0 << 11) - ((v0 * v0 * d40) >> 40) - 1;
    let v2 = (v1 << 13) + ((v1 * ((1 << 60) - v1 * d40)) >> 47);
    let e = ((v2 >> 1) & 0u64.wrapping_sub(odd)).wrapping_sub(v2.wrapping_mul(d63));
    let v3 = (v2 << 31).wrapping_add(((v2 as u128 * e as u128) >> 65) as u64);
    let t = v3 as u128 * d as u128 + d as u128;
    v3.wrapping_sub(((t >> 64) as u64).wrapping_add(d))
}

/// The inverse for dividing three words by two, floor((2^192 - 1) / d) -
/// 2^64. See algorithm 6 in the same article.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn inverse_pair(d: u128) -> u64 {
    let (d1, d0) = ((d >> 64) as u64, d as u64);
    let mut v = inverse(d1);
    let (mut p, carry) = d1.wrapping_mul(v).overflowing_add(d0);
    // Both corrections are common, so avoid branches.
    let again = carry & (p >= d1);
    v = v.wrapping_sub(carry as u64 + again as u64);
    p = p.wrapping_sub(d1 & 0u64.wrapping_sub(carry as u64));
    p = p.wrapping_sub(d1 & 0u64.wrapping_sub(again as u64));
    let t = v as u128 * d0 as u128;
    let (p, carry) = p.overflowing_add((t >> 64) as u64);
    if carry {
        v = v.wrapping_sub(1);
        if (p as u128) << 64 | t as u64 as u128 >= d {
            v = v.wrapping_sub(1);
        }
    }
    v
}

/// Quotient and remainder of (u, low) / d, for u < d and the inverse of d.
/// Algorithm 4.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn two_by_one(u: u64, low: u64, d: u64, v: u64) -> (u64, u64) {
    let t = v as u128 * u as u128;
    let t = t.wrapping_add((u as u128) << 64 | low as u128);
    let mut q = ((t >> 64) as u64).wrapping_add(1);
    let mut rem = low.wrapping_sub(q.wrapping_mul(d));
    // Taken about half the time, so avoid a branch.
    let high = 0u64.wrapping_sub((rem > t as u64) as u64);
    q = q.wrapping_add(high);
    rem = rem.wrapping_add(high & d);
    if rem >= d {
        rare();
        q = q.wrapping_add(1);
        rem -= d;
    }
    (q, rem)
}

/// Mark a branch as unlikely.
#[cold]
#[inline(always)]
const fn rare() {}

/// Quotient and remainder of (u, low) / d, for u < d and the inverse of d.
/// Algorithm 5.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn three_by_two(u: u128, low: u64, d: u128, v: u64) -> (u64, u128) {
    let (d1, d0) = ((d >> 64) as u64, d as u64);
    let t = (v as u128 * (u >> 64)).wrapping_add(u);
    let mut q = (t >> 64) as u64;
    let r1 = (u as u64).wrapping_sub(q.wrapping_mul(d1));
    let mut rem = ((r1 as u128) << 64 | low as u128)
        .wrapping_sub(d0 as u128 * q as u128)
        .wrapping_sub(d);
    q = q.wrapping_add(1);
    let high = 0u64.wrapping_sub(((rem >> 64) as u64 >= t as u64) as u64);
    q = q.wrapping_add(high);
    rem = rem.wrapping_add(((high & d1) as u128) << 64 | (high & d0) as u128);
    if rem >= d {
        q = q.wrapping_add(1);
        rem -= d;
    }
    (q, rem)
}

/// Bring down one limb and divide by a divisor of the given length, whose
/// top bit is set. The remainder must be below the divisor. Limbs above the
/// length are zero in both.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn digit<const N: usize>(
    rem: [u64; N],
    next: u64,
    d: &[u64; N],
    v: u64,
    len: usize,
) -> (u64, [u64; N]) {
    if len == 1 {
        let (q, r) = two_by_one(rem[0], next, d[0], v);
        return (q, word(r));
    }
    let top = (d[len - 1] as u128) << 64 | d[len - 2] as u128;
    let u = (rem[len - 1] as u128) << 64 | rem[len - 2] as u128;
    let third = if len > 2 { rem[len - 3] } else { next };
    // Equal leading limbs select the largest digit.
    let (mut q, r, over) = if u < top {
        let (q, r) = three_by_two(u, third, top, v);
        (q, r, false)
    } else {
        // Here (u, third) - q × top = third + top.
        let (r, over) = top.overflowing_add(third as u128);
        (u64::MAX, r, over)
    };
    // Subtract the digit times the lower limbs.
    let (mut z, mut borrow, mut i) = ([0; N], 0u64, 0);
    while i + 2 < len {
        let limb = if i == 0 { next } else { rem[i - 1] };
        let t = q as u128 * d[i] as u128 + borrow as u128;
        let (x, b) = limb.overflowing_sub(t as u64);
        z[i] = x;
        borrow = (t >> 64) as u64 + b as u64;
        i += 1;
    }
    let (r, low) = r.overflowing_sub(borrow as u128);
    z[len - 2] = r as u64;
    z[len - 1] = (r >> 64) as u64;
    if low && !over {
        // The leading two limbs overestimate the digit by one.
        q -= 1;
        z = add(z, *d, false).0;
        if len < N {
            // The carry cancels the borrow.
            z[len] = 0;
        }
    }
    (q, z)
}

/// A quotient with its remainder and divisor, both shifted left by the same
/// count.
pub(crate) struct Quotient<const N: usize> {
    /// The quotient, rounded down.
    pub(crate) quotient: [u64; N],
    /// The shifted remainder.
    pub(crate) rem: [u64; N],
    /// The divisor in the same units as the remainder.
    pub(crate) divisor: [u64; N],
    /// The shift.
    pub(crate) shift: u32,
}

/// Divide two words by one when hi < d. The quotient fits one word,
/// and so does the exact remainder. Recover it modulo the word radix.
#[inline]
pub(crate) const fn divide_word(lo: u64, hi: u64, d: u64) -> (u64, u64) {
    let n = (hi as u128) << 64 | lo as u128;
    let q = (n / d as u128) as u64;
    (q, lo.wrapping_sub(q.wrapping_mul(d)))
}

/// Long division of 2N limbs by a nonzero divisor above the high half.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn divide<const N: usize>(
    (lo, hi): ([u64; N], [u64; N]),
    divisor: [u64; N],
) -> Quotient<N> {
    // A one-off divisor cannot amortize building a reciprocal. Let
    // the x86-64 compiler lower the native quotient. Constant powers
    // still use their precomputed reciprocals in divide_power.
    if N == 1 && cfg!(target_arch = "x86_64") {
        let (q, r) = divide_word(lo[0], hi[0], divisor[0]);
        return Quotient {
            quotient: word(q),
            rem: word(r),
            divisor,
            shift: 0,
        };
    }
    if N > 2 && is_word(&divisor) {
        return divide_by_word((lo, hi), divisor[0]);
    }
    if N > 2 && bits(&divisor) <= 128 {
        return divide_pair((lo, hi), divisor);
    }
    let shift = 64 * N as u32 - bits(&divisor);
    let d = shift_left(divisor, shift);
    let low = shift_left(lo, shift);
    let mut rem = if shift == 0 {
        hi
    } else {
        shift_right(lo, hi, 64 * N as u32 - shift)
    };
    let v = if N == 1 {
        inverse(d[0])
    } else {
        inverse_pair((d[N - 1] as u128) << 64 | d[N - 2] as u128)
    };
    let (mut quotient, mut j) = ([0; N], N);
    while j > 0 {
        j -= 1;
        (quotient[j], rem) = digit(rem, low[j], &d, v, N);
    }
    Quotient {
        quotient,
        rem,
        divisor: d,
        shift,
    }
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

/// [`divide`] for a nonzero divisor of one limb.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn divide_by_word<const N: usize>(
    (lo, hi): ([u64; N], [u64; N]),
    d: u64,
) -> Quotient<N> {
    let shift = d.leading_zeros();
    let d = d << shift;
    let v = inverse(d);
    let low = shift_left_bits(lo, 0, shift);
    // The high half is below the divisor.
    let mut rem = hi[0] << shift | (lo[N - 1] >> 1) >> (63 - shift);
    let (mut quotient, mut j) = ([0; N], N);
    while j > 0 {
        j -= 1;
        if N > 2 && rem == 0 && low[j] < d {
            rem = low[j];
        } else {
            (quotient[j], rem) = two_by_one(rem, low[j], d, v);
        }
    }
    Quotient {
        quotient,
        rem: word(rem),
        divisor: word(d),
        shift,
    }
}

/// [`divide`] for a nonzero divisor of at most two limbs. Each digit then
/// takes the same time at every width.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn divide_pair<const N: usize>(
    (lo, hi): ([u64; N], [u64; N]),
    divisor: [u64; N],
) -> Quotient<N> {
    let d = pair(divisor);
    let shift = d.leading_zeros();
    let d = d << shift;
    let low = shift_left(lo, shift);
    // The high half is below the divisor, and so fits two limbs.
    let carry = (lo[N - 1] as u128) << 64 | lo[N - 2] as u128;
    let mut rem = pair(hi) << shift | (carry >> 1) >> (127 - shift);
    let v = inverse_pair(d);
    let (mut quotient, mut j) = ([0; N], N);
    while j > 0 {
        j -= 1;
        // The dividend often has fewer limbs than there is room for.
        let short = rem << 64 | low[j] as u128;
        if rem >> 64 == 0 && short < d {
            rem = short;
        } else {
            (quotient[j], rem) = three_by_two(rem, low[j], d, v);
        }
    }
    Quotient {
        quotient,
        rem: unpair(rem),
        divisor: unpair(d),
        shift,
    }
}

/// A power of ten prepared for long division. Unlike [`Reciprocal`], the
/// quotient can use all N limbs, and only the limbs of the divisor take part.
#[derive(Clone, Copy)]
pub(crate) struct Divisor<const N: usize> {
    /// The power of ten.
    pub(crate) power: [u64; N],
    /// The power shifted left until the top bit of its last limb is set.
    pub(crate) scaled: [u64; N],
    /// The shift, below 64.
    shift: u32,
    /// The inverse of the leading limbs.
    inverse: u64,
    /// The number of limbs.
    len: usize,
}

impl<const N: usize> Divisor<N> {
    /// Prepare every power that fits N limbs.
    pub(crate) const fn table<const COUNT: usize>() -> [Self; COUNT] {
        let mut t = [Self {
            power: [0; N],
            scaled: [0; N],
            shift: 0,
            inverse: 0,
            len: 0,
        }; COUNT];
        let mut k = 0;
        while k < COUNT {
            let next = Self::power(k as u32);
            assert!(next.is_some());
            if let Some(d) = next {
                t[k] = d;
            }
            k += 1;
        }
        assert!(Self::power(COUNT as u32).is_none());
        t
    }

    /// Prepare 10^k, unless it needs more than N limbs.
    pub(crate) const fn power(k: u32) -> Option<Self> {
        let (mut power, mut i) = (word::<N>(1), 0);
        while i < k {
            let (next, carry) = scale(power, 10, 0);
            if carry != 0 {
                return None;
            }
            power = next;
            i += 1;
        }
        let n = bits(&power);
        let len = n.div_ceil(64) as usize;
        let shift = 64 * len as u32 - n;
        let scaled = shift_left_bits(power, 0, shift);
        let inverse = if len == 1 {
            inverse(scaled[0])
        } else {
            inverse_pair((scaled[len - 1] as u128) << 64 | scaled[len - 2] as u128)
        };
        Some(Self {
            power,
            scaled,
            shift,
            inverse,
            len,
        })
    }
}

/// Fixed scales know at compile time if normalization has supplied
/// a whole zero word. Dividing by (d,0) after saving the low word
/// uses two 2/1 steps and the same reciprocal. Keep runtime divisors
/// on the regular path to avoid an additional data-dependent branch.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn divide_fixed_power<const N: usize>(m: Pair<N>, t: &Divisor<N>) -> Pair<N> {
    if N != 2 || t.scaled[0] != 0 {
        return divide_power(m, t);
    }
    let low = shift_left_bits(m.0, 0, t.shift);
    let high = shift_left_bits(m.1, m.0[1], t.shift);
    let d = t.scaled[1];
    let (hi, r) = two_by_one(high[1], high[0], d, t.inverse);
    let (lo, r) = two_by_one(r, low[1], d, t.inverse);
    (
        unpair((hi as u128) << 64 | lo as u128),
        unpair((r as u128) << 64 | low[0] as u128),
    )
}

/// Quotient and shifted remainder. The high half must be below the power.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn divide_power<const N: usize>(
    (lo, hi): ([u64; N], [u64; N]),
    t: &Divisor<N>,
) -> ([u64; N], [u64; N]) {
    let low = shift_left_bits(lo, 0, t.shift);
    let mut rem = shift_left_bits(hi, lo[N - 1], t.shift);
    let (mut q, mut j) = ([0; N], N);
    // A constant length unrolls the loop of the longest divisors.
    if t.len == N {
        while j > 0 {
            j -= 1;
            (q[j], rem) = digit(rem, low[j], &t.scaled, t.inverse, N);
        }
        return (q, rem);
    }
    while j > 0 {
        j -= 1;
        (q[j], rem) = digit(rem, low[j], &t.scaled, t.inverse, t.len);
    }
    (q, rem)
}

/// Split off the low 36 digits.
pub(crate) const fn split_half(m: [u64; 4]) -> ([u64; 4], u128) {
    const HALF: &Divisor<4> = &<Limbs as Tables<4>>::DIVISORS[36];
    let (q, rem) = divide_power((m, [0; 4]), HALF);
    (q, pair(unshift(rem, HALF.shift)))
}

#[cfg(test)]
mod tests {
    use ruint::Uint;

    use super::{
        Divisor, accumulate, digits, divide, divide_power, far, mul, powers, reciprocals, root,
        split, split_far, sub,
    };

    /// Fewer random cases without optimization, where each takes far longer.
    const fn cases(n: usize) -> usize {
        if cfg!(debug_assertions) { n / 50 } else { n }
    }

    /// Edge limbs and a simple mixing generator.
    fn limb(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(0xd134_2543_de82_ef95).wrapping_add(1);
        let x = *state ^ (*state >> 29);
        [0, 1, u64::MAX, 1 << 63, x, x, x >> 40, x][(x % 8) as usize]
    }

    /// Join halves as an independent integer type.
    fn join<const N: usize, const B: usize, const L: usize>(a: Pair<N>) -> Uint<B, L> {
        let mut z = [0; L];
        z[..N].copy_from_slice(&a.0);
        z[N..].copy_from_slice(&a.1);
        Uint::from_limbs(z)
    }
    type Pair<const N: usize> = ([u64; N], [u64; N]);

    fn check<const N: usize, const B: usize, const L: usize, const T: usize, const C: usize>(
        p: usize,
    ) {
        let (tens, cuts) = (powers::<N, T>(), reciprocals::<N, C>(p));
        let ten = Uint::<B, L>::from(10);
        let mut state = N as u64;
        for _ in 0..cases(20_000) {
            let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
            let (a, b, c) = (next(), next(), next());
            let (x, y) = (join::<N, B, L>((a, [0; N])), join::<N, B, L>((b, [0; N])));
            assert_eq!(join::<N, B, L>(mul(a, b)), x * y);
            assert_eq!(sub(a, b, false).1, x < y);
            for subtract in [false, true] {
                let m = mul(a, [c[0] >> 1; N].map(|d| d >> 8));
                if N == 1 && m.1[0] >> 62 != 0 {
                    continue;
                }
                let (lo, hi, negative) = accumulate(m, (b, [0; N]), subtract);
                let (m, z) = (join::<N, B, L>(m), join::<N, B, L>((lo, hi)));
                let want = match (subtract, m >= y) {
                    (false, _) => (m + y, false),
                    (true, true) => (m - y, false),
                    (true, false) => (y - m, true),
                };
                if (z, negative) != want {
                    assert!(!subtract && m.checked_add(y).is_none(), "{m} {y}");
                }
            }
            for (k, t) in cuts.iter().enumerate().skip(1) {
                // Include the largest dividend and both sides of a multiple.
                let d = ten.pow(Uint::from(k));
                let bound = d * ten.pow(Uint::from(p));
                let (q, _) = (join::<N, B, L>((a, b)) % bound).div_rem(d);
                for m in [
                    bound - Uint::from(1),
                    q * d,
                    q * d + d - Uint::from(1),
                    q * d + x % d,
                ] {
                    let l = m.as_limbs();
                    let half = |i: usize| core::array::from_fn(|j| l[i + j]);
                    let (q, r) = split((half(0), half(N)), t);
                    let (u, v) = m.div_rem(d);
                    assert_eq!(join::<N, B, L>((q, [0; N])), u, "{m} / 10^{k}");
                    assert_eq!(join::<N, B, L>((r, [0; N])), v, "{m} % 10^{k}");
                    if !m.is_zero() {
                        let n = m.to_string().len();
                        assert_eq!(digits((half(0), half(N)), &tens), n);
                    }
                }
            }
        }
    }

    /// Divisors and digits next to every correction step.
    fn check_divide<const N: usize, const B: usize, const L: usize>() {
        let mut state = 7 * N as u64;
        for i in 0..cases(400_000) {
            let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
            let (mut d, q, x) = (next(), next(), next());
            let mut skip = i % (64 * N);
            for l in d.iter_mut().rev() {
                // Vary the length of the divisor.
                *l = if skip >= 64 { 0 } else { *l >> skip };
                skip = skip.saturating_sub(64);
            }
            if d == [0; N] {
                d[0] = 1;
            }
            let wide = |a| join::<N, B, L>((a, [0; N]));
            let (y, q) = (wide(d), wide(q));
            for rem in [Uint::ZERO, y - Uint::from(1), wide(x) % y] {
                let m = q * y + rem;
                let l = m.as_limbs();
                let half = |i: usize| core::array::from_fn(|j| l[i + j]);
                let z = divide((half(0), half(N)), d);
                assert_eq!(wide(z.quotient), q, "{m} / {y}");
                assert_eq!(wide(z.divisor), y << z.shift);
                assert_eq!(wide(z.rem), rem << z.shift, "{m} % {y}");
            }
        }
    }

    /// Roots next to squares, where an estimate needs its correction.
    fn check_root<const N: usize, const B: usize, const L: usize>() {
        let mut state = 11 * N as u64;
        for i in 0..cases(400_000) {
            let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
            let (x, y) = (next(), next());
            // Half of the roots keep all their bits, and many of those start
            // with ones, which makes the largest digits.
            let mut x = x;
            if i % 4 == 0 {
                x.iter_mut()
                    .rev()
                    .take(i / 4 % N)
                    .for_each(|l| *l = u64::MAX);
            }
            let q = join::<N, B, L>((x, [0; N])) >> (i % 2 * (i % (64 * N)));
            let square = q * q;
            let one = Uint::from(1);
            for (m, want) in [
                (square, Some(q)),
                (square + q, Some(q)),
                (square + (q << 1), Some(q)),
                (square.saturating_sub(one), q.checked_sub(one)),
                (join::<N, B, L>((x, y)) >> (i % (128 * N)), None),
            ] {
                if m.is_zero() {
                    continue;
                }
                let l = m.as_limbs();
                let half = |i: usize| core::array::from_fn(|j| l[i + j]);
                let z = join::<N, B, L>((root((half(0), half(N))), [0; N]));
                if let Some(q) = want {
                    assert_eq!(z, q, "{m}");
                }
                assert!(z * z <= m && m - z * z <= z << 1, "{m}");
            }
        }
    }

    #[test]
    fn roots_match_squares() {
        check_root::<1, 128, 2>();
        check_root::<2, 256, 4>();
        check_root::<3, 384, 6>();
        check_root::<4, 512, 8>();
        check_root::<8, 1024, 16>();
    }

    #[test]
    fn native_quotient_and_wrapped_remainder() {
        const TOP: (u64, u64) = super::divide_word(u64::MAX, u64::MAX - 1, u64::MAX);
        assert_eq!(TOP, (u64::MAX, u64::MAX - 1));
        for d in [1, 3, 10, 1 << 53, (1 << 53) + 1, 1 << 63, u64::MAX] {
            for hi in [0, d / 2, d - 1] {
                for lo in [0, 1, u64::MAX / 2, u64::MAX] {
                    let (q, r) = super::divide_word(lo, hi, d);
                    let n = (hi as u128) << 64 | lo as u128;
                    assert!(r < d);
                    assert_eq!(q as u128 * d as u128 + r as u128, n);
                }
            }
        }
    }

    #[test]
    fn long_division_matches_ruint() {
        check_divide::<1, 128, 2>();
        check_divide::<2, 256, 4>();
        check_divide::<3, 384, 6>();
        check_divide::<4, 512, 8>();
        check_divide::<8, 1024, 16>();
    }

    /// Every power that fits, with quotients that use all of the limbs.
    fn check_power<const N: usize, const B: usize, const L: usize>() {
        let mut state = 3 * N as u64;
        let mut k = 0;
        while let Some(t) = Divisor::<N>::power(k) {
            for _ in 0..4_000 {
                let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
                let wide = |a| join::<N, B, L>((a, [0; N]));
                let y = wide(t.power);
                assert_eq!(y, Uint::from(10).pow(Uint::from(k)));
                let (q, x) = (wide(next()), wide(next()));
                let mid = y >> 1;
                for rem in [
                    Uint::ZERO,
                    y - Uint::from(1),
                    mid,
                    mid.saturating_sub(Uint::from(1)),
                    (mid + Uint::from(1)) % y,
                    x % y,
                ] {
                    let m = q * y + rem;
                    let l = m.as_limbs();
                    let half = |i: usize| core::array::from_fn(|j| l[i + j]);
                    let z = divide_power((half(0), half(N)), &t);
                    assert_eq!(super::divide_fixed_power((half(0), half(N)), &t), z);
                    assert_eq!(wide(z.0), q, "{m} / 10^{k}");
                    assert_eq!(wide(z.1), rem << t.shift, "{m} % 10^{k}");
                }
            }
            k += 1;
        }
        // One more digit than the largest value below 2^(64 N).
        assert_eq!(k, (64.0 * N as f64 * 2f64.log10()) as u32 + 1);
    }

    #[test]
    fn powers_divide_like_ruint() {
        check_power::<1, 128, 2>();
        check_power::<2, 256, 4>();
        check_power::<4, 512, 8>();
    }

    /// Folding carries matters most when every limb is near its maximum.
    fn check_low_digits<const N: usize, const B: usize>() {
        let (mut seed, ten) = (N as u64, Uint::<B, N>::from(10));
        let block = Uint::<B, N>::from(1_000_000_000_000_000_000u64);
        for i in 0..cases(100_000) {
            let len = i % N + 1;
            let a = core::array::from_fn(|j| match j {
                _ if j >= len => 0,
                _ if i % 5 == 0 => u64::MAX - u64::from(limb(&mut seed) as u8 / 64),
                _ => limb(&mut seed),
            });
            let m = Uint::<B, N>::from_limbs(a);
            assert_eq!(super::last_digit(&a), (m % ten).to::<u8>(), "{m}");
            let mut q = a;
            assert_eq!(super::cut18(&mut q, len), (m % block).to::<u64>(), "{m}");
            assert_eq!(Uint::from_limbs(q), m / block, "{m}");
        }
        assert_eq!(super::cut18(&mut [0; N], 0), 0);
    }

    #[test]
    fn low_digits_match_ruint() {
        check_low_digits::<1, 64>();
        check_low_digits::<2, 128>();
        check_low_digits::<4, 256>();
        check_low_digits::<8, 512>();
    }

    #[test]
    fn inverse_cuts_preserve_the_preferred_scale() {
        use ruint::aliases::U256;
        let ten = U256::from(10);
        let mut seed = 12345;
        for zeros in 0..=77 {
            let factor = ten.pow(U256::from(zeros));
            for _ in 0..64 {
                let m = U256::from_limbs(core::array::from_fn(|_| limb(&mut seed)));
                let mut m = m % (U256::MAX / factor) + U256::from(1);
                if m % ten == U256::ZERO {
                    m -= U256::from(1);
                }
                let a = m * factor;
                for most in [0, 1, 15, 16, 17, 32, 64, 77, 100] {
                    let k = most.min(zeros);
                    let want = a / ten.pow(U256::from(k));
                    assert_eq!(
                        super::strip_by_inverse(a.into_limbs(), most),
                        (want.into_limbs(), k)
                    );
                }
            }
        }
        assert_eq!(
            super::strip_by_inverse([0; 4], i64::MAX),
            ([0; 4], i64::MAX)
        );
        assert_eq!(super::strip_by_inverse([1 << 63], 64), ([1 << 63], 0));
    }

    /// The inverse of one word at the ends of every seed interval.
    #[test]
    fn inverses() {
        for i in 0..1u64 << 16 {
            let base = 1 << 63 | i << 47;
            for d in [
                base,
                base + 1,
                base | ((1 << 47) - 1),
                base | i,
                base + 0x5555_5555,
            ] {
                assert_eq!(super::inverse(d), (u128::MAX / d as u128) as u64);
            }
        }
    }

    /// Longer cuts, whose divisor and remainder can fill both halves.
    fn check_far<const N: usize, const B: usize, const L: usize, const T: usize, const C: usize>(
        first: usize,
        p: usize,
    ) {
        let tens = powers::<N, T>();
        let cuts = far::<N, C>(p, first, &tens);
        let ten = Uint::<B, L>::from(10);
        let mut state = N as u64;
        for _ in 0..cases(20_000) {
            let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
            let x = join::<N, B, L>((next(), next()));
            for (i, t) in cuts.iter().enumerate() {
                let k = first + i;
                let d = ten.pow(Uint::from(k));
                let bound = ten.pow(Uint::from(2 * p));
                let bound = bound.min(d * ten.pow(Uint::from(p.min(2 * p - k))));
                let (q, _) = (x % bound).div_rem(d);
                for m in [
                    bound - Uint::from(1),
                    q * d,
                    q * d + d - Uint::from(1),
                    x % bound,
                ] {
                    let l = m.as_limbs();
                    let half = |i: usize| core::array::from_fn(|j| l[i + j]);
                    let (q, r) = split_far((half(0), half(N)), t, &tens[k]);
                    let (u, v) = m.div_rem(d);
                    assert_eq!(join::<N, B, L>((q, [0; N])), u, "{m} / 10^{k}");
                    assert_eq!(join::<N, B, L>(r), v, "{m} % 10^{k}");
                }
            }
        }
    }

    /// The first cut is the smallest precision that shares the limb count.
    #[test]
    fn far_cuts_match_ruint() {
        check_far::<1, 128, 2, 36, 25>(7, 16);
        check_far::<2, 256, 4, 72, 43>(25, 34);
        check_far::<4, 512, 8, 144, 70>(70, 70);
    }

    /// The largest cut is P + 2, for the precision that each width carries.
    #[test]
    fn arithmetic_matches_ruint() {
        check::<1, 128, 2, 36, 19>(16);
        check::<2, 256, 4, 72, 37>(34);
    }

    #[test]
    fn wide_arithmetic_matches_ruint() {
        check::<4, 512, 8, 144, 73>(70);
    }
}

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
