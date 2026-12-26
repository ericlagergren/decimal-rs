//! Results at the finest scale that fits a runtime-scaled coefficient.
//!
//! Every type with a stored scale rounds the same way. Take the exact result,
//! drop the fewest digits that make the coefficient fit, and round once. The
//! coefficient limit is a power of two, so the number of digits to drop is
//! the decimal length of the result divided by that power. No scale has to be
//! tried.
//!
//! None stands for a result next to the scale limits, or for one that only
//! the general code can report as an error.
#![expect(
    clippy::indexing_slicing,
    reason = "each table index is bounded by the length of a coefficient"
)]

use core::cmp::Ordering;

use super::kernel::quotient_parts;
use crate::{
    Rounding,
    bounded::Value,
    limbs::{
        self, Limbs, Pair, Tables, accumulate, add, bits, digits, divide, divide_power, increments,
        is_word, is_zero, mul_low, mul_wide, scale, shift_left, shift_right, sub, word,
    },
};

/// Limits of a runtime-scaled type.
pub(super) trait Format<const N: usize> {
    /// Every magnitude is below 2^BITS, except the most negative integer.
    const BITS: u32;
    /// Coarsest and finest scale.
    const SCALES: (i64, i64);
    /// Whether the coefficient is an integer in two's complement, which has
    /// no negative zero but one more negative number.
    const SIGNED: bool = true;
    /// Whether division removes trailing zeros from a rounded quotient too.
    const STRIPS: bool = false;
}

/// Magnitude and scale of a result.
pub(super) type Fitted<const N: usize> = ([u64; N], i64);

/// The shared powers of ten.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn ten<const N: usize>(k: i64) -> Option<&'static Pair<N>>
where
    Limbs: Tables<N>,
{
    if k < 0 || k >= Limbs::TEN.len() as i64 {
        return None;
    }
    Some(&Limbs::TEN[k as usize])
}

/// The input itself if the format holds it without a change of scale. That is
/// also the finest scale that preserves the quantum.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn unchanged<F: Format<N>, const N: usize>(v: Value) -> Option<Fitted<N>> {
    let (min, max) = F::SCALES;
    if v.tail || v.e > -min || v.e < -max {
        return None;
    }
    let a = v.m.into_limbs();
    let (mut m, mut above, mut i) = ([0; N], 0, 0);
    while i < a.len() {
        if i < N {
            m[i] = a[i];
        } else {
            above |= a[i];
        }
        i += 1;
    }
    above |= m[N - 1] >> (F::BITS - 64 * (N as u32 - 1));
    if above != 0 {
        return None;
    }
    Some((m, -v.e))
}

/// Drop as few digits as possible from an exact magnitude below
/// 2^(64 N + BITS).
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn fit<F: Format<N>, const N: usize>(
    neg: bool,
    m: Pair<N>,
    scale: i64,
    mode: Option<Rounding>,
) -> Option<Fitted<N>>
where
    Limbs: Tables<N>,
{
    let high = shift_right(m.0, m.1, F::BITS);
    let mut k = digits((high, [0; N]), Limbs::TEN) as i64;
    let least = k;
    let (min, max) = F::SCALES;
    if scale - max > k {
        k = scale - max;
    }
    if scale - k < min || k >= Limbs::DIVISORS.len() as i64 {
        return None;
    }
    if k == 0 {
        return Some((m.0, scale));
    }
    let d = &Limbs::DIVISORS[k as usize];
    let (q, rem) = divide_power(m, d);
    // One digit less can leave 2^BITS, the most negative integer. Signs are
    // unpredictable, so give up at either one.
    if F::SIGNED && is_zero(&sub(q, const { tenth::<N>(F::BITS) }, false).0) && least > 0 {
        return None;
    }
    let q = match round::<F, N>(neg, q, rem, &d.scaled, mode) {
        Some(q) => q,
        None => return None,
    };
    Some((q, scale - k))
}

/// The same for a nonzero number without a tail, if its magnitude is in
/// range.
pub(super) const fn fit_value<F: Format<N>, const N: usize>(
    v: &Value,
    mode: Option<Rounding>,
) -> Option<Fitted<N>>
where
    Limbs: Tables<N>,
{
    let m = v.m.into_limbs();
    if v.tail || v.m.bit_len() > 64 * N + F::BITS as usize {
        return None;
    }
    let (mut lo, mut hi, mut i) = ([0; N], [0; N], 0);
    while i < N {
        (lo[i], hi[i]) = (m[i], m[N + i]);
        i += 1;
    }
    fit::<F, N>(v.neg, (lo, hi), -v.e, mode)
}

/// Round a quotient that is below 2^BITS. None if it leaves that range or is
/// inexact without a rounding mode.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn round<F: Format<N>, const N: usize>(
    neg: bool,
    q: [u64; N],
    rem: [u64; N],
    divisor: &[u64; N],
    mode: Option<Rounding>,
) -> Option<[u64; N]> {
    // Rounding to nearest compares the distance to the next integer with the
    // remainder. A borrow also rounds up the tie. No exact quotient rounds up.
    let tie = match mode {
        Some(Rounding::HalfEven) => Some(q[0] & 1 == 1),
        Some(Rounding::HalfUp) => Some(true),
        Some(Rounding::HalfDown) => Some(false),
        Some(Rounding::HalfCeiling) => Some(!neg),
        Some(Rounding::HalfFloor) => Some(neg),
        _ => None,
    };
    if let Some(tie) = tie {
        let rest = sub(*divisor, rem, false).0;
        return raised::<F, N>(q, sub(rest, rem, tie).1);
    }
    if is_zero(&rem) {
        return Some(q);
    }
    let Some(mode) = mode else { return None };
    let (twice, carry) = limbs::double(rem, false);
    let (gap, below) = sub(twice, *divisor, false);
    let (below, tie) = (below & !carry, is_zero(&gap) & !carry);
    increment::<F, N>(neg, q, below, tie, mode)
}

/// Round an inexact quotient, given whether the discarded part is below half
/// a unit or equal to it.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn increment<F: Format<N>, const N: usize>(
    neg: bool,
    q: [u64; N],
    below: bool,
    tie: bool,
    mode: Rounding,
) -> Option<[u64; N]> {
    raised::<F, N>(q, increments(neg, &q, below, tie, mode))
}

/// Add one unless the result needs more bits.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn raised<F: Format<N>, const N: usize>(q: [u64; N], up: bool) -> Option<[u64; N]> {
    // The bit above the coefficient keeps the carry.
    let q = add(q, [0; N], up).0;
    if !is_zero(&shift_right(q, [0; N], F::BITS)) {
        return None;
    }
    Some(q)
}

/// Remove trailing zeros, up to a limit.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn strip<const N: usize>(mut q: [u64; N], most: i64) -> ([u64; N], i64)
where
    Limbs: Tables<N>,
{
    // Most quotients end in another digit.
    if q[0] & 1 == 1 || limbs::last_digit(&q) != 0 {
        return (q, 0);
    }
    // Each decimal zero is also a binary one.
    let mut left = most;
    if q[0] != 0 && (q[0].trailing_zeros() as i64) < left {
        left = q[0].trailing_zeros() as i64;
    }
    let (mut zeros, mut step) = (0, 16 * N as i64);
    while step > 0 && left > 0 {
        if step <= left {
            let (z, exact) = if is_word(&q) && step <= 16 {
                let d = limbs::TEN[step as usize];
                (word(q[0] / d), q[0].is_multiple_of(d))
            } else {
                let (z, rem) = divide_power((q, [0; N]), &Limbs::DIVISORS[step as usize]);
                (z, is_zero(&rem))
            };
            if exact {
                q = z;
                zeros += step;
                left -= step;
            }
        }
        step /= 2;
    }
    (q, zeros)
}

/// The largest k with 10^k ≤ 2^n, for n through 512.
const fn places(n: u32) -> i64 {
    // floor(2^32 log10(2)). No 2^n in this range is close enough to a power
    // of ten for the truncation to matter.
    ((n as u64 * 1_292_913_986) >> 32) as i64
}

/// Compute floor(2^n / 10).
const fn tenth<const N: usize>(n: u32) -> [u64; N] {
    // No power of two ends in zero, so that its predecessor has the same
    // tenth.
    let (mut max, mut i) = ([0u64; N], 0);
    while i < n {
        max[(i / 64) as usize] |= 1 << (i % 64);
        i += 1;
    }
    let (mut q, mut rem, mut j) = ([0; N], 0u128, N);
    while j > 0 {
        j -= 1;
        rem = rem << 64 | max[j] as u128;
        q[j] = (rem / 10) as u64;
        rem %= 10;
    }
    q
}

/// Divide nonzero magnitudes whose quotient has the given preferred scale.
///
/// An exact quotient keeps no zeros beyond that scale. Any other has as many
/// digits as fit.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn quotient<F: Format<N>, const N: usize>(
    neg: bool,
    a: [u64; N],
    b: [u64; N],
    preferred: i64,
    mode: Option<Rounding>,
) -> Option<Fitted<N>>
where
    Limbs: Tables<N>,
{
    let (min, max) = F::SCALES;
    // Totals often divide evenly by a quantity.
    if is_word(&a) && is_word(&b) && preferred >= min && preferred <= max {
        let (q, exact) = (a[0] / b[0], a[0].is_multiple_of(b[0]));
        // Only the negative limit divided by one sets a higher bit.
        if exact && is_zero(&shift_right(word(q), [0; N], F::BITS)) {
            return Some((word(q), preferred));
        }
    }
    // Binary lengths leave two candidates for the most places t that keep the
    // quotient below 2^BITS. Start with the larger one, whose quotient is
    // below 2^(BITS + 2).
    let mut t = places(F::BITS + bits(&b) + 1 - bits(&a));
    if t > max - preferred {
        t = max - preferred;
    }
    let Some(power) = ten(t) else { return None };
    let mut m = mul_wide(a, power);
    let bound = (
        shift_left(b, F::BITS),
        shift_right(b, [0; N], 64 * N as u32 - F::BITS),
    );
    let fits = limbs::less(m, &bound);
    // One place less is the same as dividing by ten times b. The choice is
    // unpredictable, so avoid a branch unless the product overflows.
    let (tenfold, carry) = scale(b, 10, 0);
    t -= !fits as i64;
    let d = if carry == 0 {
        limbs::select(fits, b, tenfold)
    } else {
        if !fits {
            let Some(power) = ten(t) else { return None };
            m = mul_wide(a, power);
        }
        b
    };
    let Some((mut q, lost, half)) = quotient_parts(m, d) else {
        return None;
    };
    if F::SIGNED && neg && is_zero(&sub(q, const { tenth::<N>(F::BITS) }, false).0) {
        // One more place can leave 2^BITS, the most negative integer.
        return None;
    }
    if lost {
        let Some(mode) = mode else { return None };
        let below = matches!(half, Ordering::Less);
        let tie = matches!(half, Ordering::Equal);
        q = match increment::<F, N>(neg, q, below, tie, mode) {
            Some(q) => q,
            None => return None,
        };
    }
    let mut scale = preferred + t;
    if !lost || F::STRIPS {
        let least = if F::STRIPS && preferred < 0 {
            0
        } else {
            preferred
        };
        let zeros;
        // Formats that strip even inexact results often have no
        // removable digits. Test these by inverse multiplication.
        // Keep the large prepared cuts for long runs of exact zeros.
        (q, zeros) = if F::STRIPS && lost {
            limbs::strip_by_inverse(q, scale - least)
        } else {
            strip(q, scale - least)
        };
        scale -= zeros;
    }
    if scale < min {
        return None;
    }
    Some((q, scale))
}

/// Append zeros if the result stays below 2^most.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn raise<const N: usize>(m: Pair<N>, places: i64, most: u32) -> Option<Pair<N>>
where
    Limbs: Tables<N>,
{
    if N == 1 && places == 0 {
        return Some(m);
    }
    let Some(power) = ten(places) else {
        return None;
    };
    let len = if is_zero(&m.1) {
        bits(&m.0)
    } else {
        64 * N as u32 + bits(&m.1)
    } as i64;
    // 3402/1024 is just above log2(10).
    if len + ((places * 3402) >> 10) + 1 > most as i64 {
        return None;
    }
    if N > 1 && places <= 19 {
        let (lo, c) = scale(m.0, limbs::TEN[places as usize], 0);
        return Some((lo, scale(m.1, limbs::TEN[places as usize], c).0));
    }
    // Either the number or the power fits N limbs.
    Some(if is_zero(&m.1) {
        mul_wide(m.0, power)
    } else {
        mul_wide(power.0, &m)
    })
}

/// Add an exact product and another number at the finer scale, then round
/// once. A zero sum is left to the general code, which determines its sign.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn fused<F: Format<N>, const N: usize>(
    (neg, m, scale): (bool, Pair<N>, i64),
    (minus, c, s): (bool, Pair<N>, i64),
    mode: Option<Rounding>,
) -> Option<Fused<N>>
where
    Limbs: Tables<N>,
{
    // Scale the coarser operand. Either one can be, unpredictably, so swap
    // them without a branch.
    let swap = s < scale;
    let gap = if swap { scale - s } else { s - scale };
    let finer = if swap { scale } else { s };
    let x = (limbs::select(swap, c.0, m.0), limbs::select(swap, c.1, m.1));
    let y = (limbs::select(swap, m.0, c.0), limbs::select(swap, m.1, c.1));
    let first = (neg & !swap) | (minus & swap);
    // The sum has one more bit. Its part above 2^BITS must fit N limbs.
    let most = 64 * N as u32 + F::BITS - 1;
    let Some(x) = raise(x, gap, most) else {
        return None;
    };
    let (lo, hi, negative) = accumulate(x, y, neg != minus);
    // Two products of the most negative integer add up to 2^(64 N + BITS).
    if is_zero(&lo) && is_zero(&hi) || bits(&hi) > F::BITS {
        return None;
    }
    let neg = first != negative;
    match fit::<F, N>(neg, (lo, hi), finer, mode) {
        Some((m, scale)) => Some((neg, m, scale)),
        None => None,
    }
}

/// Sign, magnitude and scale of a sum.
pub(super) type Fused<const N: usize> = (bool, [u64; N], i64);

/// Remainder of truncating division at the finer scale, for a nonzero
/// divisor.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn remainder<const N: usize>(
    (a, s): ([u64; N], i64),
    (b, t): ([u64; N], i64),
) -> Option<Fitted<N>>
where
    Limbs: Tables<N>,
{
    let (mut m, mut d, scale) = ((a, [0; N]), b, s);
    let scale = if s >= t {
        if s > t {
            let y = match ten(s - t) {
                Some(p) => mul_wide(b, p),
                // The table covers every number of 2N limbs.
                None => return Some((a, s)),
            };
            if !is_zero(&y.1) {
                // The divisor exceeds N limbs, and so the dividend.
                return Some((a, s));
            }
            d = y.0;
        }
        scale
    } else {
        let Some(x) = raise(m, t - s, 128 * N as u32) else {
            return None;
        };
        m = x;
        t
    };
    if is_zero(&m.1) {
        if is_word(&m.0) && is_word(&d) {
            return Some((word(m.0[0] % d[0]), scale));
        }
        if N == 2 {
            let rem = limbs::pair(m.0) % limbs::pair(d);
            return Some((limbs::unpair(rem), scale));
        }
        if sub(m.0, d, false).1 {
            return Some((m.0, scale));
        }
    } else if !sub(m.1, d, false).1 {
        // The quotient has more than N limbs. Reduce the high half first.
        let z = divide((m.1, [0; N]), d);
        m.1 = shift_right(z.rem, [0; N], z.shift);
    }
    let z = divide(m, d);
    Some((shift_right(z.rem, [0; N], z.shift), scale))
}

/// Square root of a nonzero magnitude.
///
/// An exact root keeps no zeros beyond half of the scale, rounded up. Any
/// other has as many digits as fit. No root is halfway between two integers,
/// because q² + q + 1/4 is not an integer.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn root<F: Format<N>, const N: usize>(
    a: [u64; N],
    s: i64,
    mode: Rounding,
) -> Option<Fitted<N>>
where
    Limbs: Tables<N>,
{
    let (min, max) = F::SCALES;
    let preferred = (s + 1) >> 1;
    // A short square needs no zeros. An odd scale lends one digit.
    let (m, high) = scale(a, if s & 1 == 0 { 1 } else { 10 }, 0);
    if high == 0
        && is_word(&m)
        && let Some(q) = limbs::square_root(m[0])
        && preferred >= min
        && preferred <= max
    {
        return Some((word(q), preferred));
    }
    // Find the largest even total scale whose radicand is below 2^(2 BITS).
    let mut t = ((2 * F::BITS as i64 - bits(&a) as i64) * 1233) >> 12;
    let capped = s + t >= 2 * max;
    if capped {
        t = 2 * max - s;
    }
    // The binary length can also leave one digit unused.
    let odd = (s + t) & 1 != 0;
    t -= odd as i64;
    let Some(power) = ten(t) else { return None };
    let mut m = mul_wide(a, power);
    if odd {
        let (lo, c) = scale(m.0, 100, 0);
        let (hi, c) = scale(m.1, 100, c);
        let high = shift_right(hi, [0; N], 2 * F::BITS - 64 * N as u32);
        if c == 0 && is_zero(&high) {
            m = (lo, hi);
            t += 2;
        }
    }
    let mut q = limbs::root(m);
    let mut scale = (s + t) >> 1;
    // The remainder is at most 2 q, which fits.
    let rem = sub(m.0, mul_low(q, q), false).0;
    if is_zero(&rem) {
        let zeros;
        (q, zeros) = strip(q, scale - preferred);
        scale -= zeros;
    } else {
        let above = sub(q, rem, false).1;
        q = match increment::<F, N>(false, q, !above, false, mode) {
            Some(q) => q,
            None => return None,
        };
    }
    if scale < min {
        return None;
    }
    Some((q, scale))
}

#[cfg(test)]
mod tests;
