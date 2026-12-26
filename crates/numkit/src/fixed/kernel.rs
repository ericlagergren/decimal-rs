//! Products and quotients rounded to a fixed number of places.
//!
//! Every fixed type calls these functions with the N limbs of its magnitudes.
//! The choice of algorithm depends on the width and lives here, so that types
//! of equal width always share it. The number of places to move is known at
//! compile time, and the prepared powers fold into the code. Everything is a
//! `const fn`.
#![expect(
    clippy::indexing_slicing,
    reason = "loops visit exactly the limbs of each array"
)]

use core::cmp::Ordering;

use crate::{
    ConversionError, Rounding,
    bounded::{Value, Wide, power},
    limbs::{
        self, Divisor, Limbs, Tables, add, divide, divide_fixed_power, divide_power, is_word,
        is_zero, mul, pair, sub, unpair, word,
    },
};

/// How to move the decimal point of an exact coefficient.
pub(super) enum Shift<const N: usize> {
    /// The coefficient is at the output scale.
    None,
    /// Divide by a power of ten.
    Drop(Divisor<N>),
    /// Multiply by a power of ten.
    Raise([u64; N]),
    /// Divide by a power that exceeds N limbs.
    FarDrop,
    /// Multiply by a power that exceeds N limbs.
    FarRaise,
}

impl<const N: usize> Shift<N> {
    /// Drop the given number of places, or append places if it is negative.
    pub(super) const fn new(places: i32) -> Self {
        // No power beyond 10^77 fits four limbs.
        let k = places.unsigned_abs();
        let power = if k > 77 { None } else { Divisor::power(k) };
        match power {
            _ if places == 0 => Self::None,
            Some(d) if places > 0 => Self::Drop(d),
            Some(d) => Self::Raise(d.power),
            None if places > 0 => Self::FarDrop,
            None => Self::FarRaise,
        }
    }
}

/// Magnitude of a coefficient that fits N limbs, at most two.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn limbs<const N: usize>(x: i128) -> [u64; N] {
    let m = x.unsigned_abs();
    if N == 1 { word(m as u64) } else { unpair(m) }
}

/// The inverse of [`limbs`].
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn join<const N: usize>(m: [u64; N]) -> u128 {
    if N == 1 { m[0] as u128 } else { pair(m) }
}

/// Place a magnitude in eight limbs.
pub(super) const fn wide<const N: usize>((lo, hi): ([u64; N], [u64; N])) -> [u64; 8] {
    const { assert!(N <= 4) };
    let (mut z, mut i) = ([0; 8], 0);
    while i < N {
        z[i] = lo[i];
        z[i + N] = hi[i];
        i += 1;
    }
    z
}

/// Four limbs starting at the given index.
const fn half(a: [u64; 8], at: usize) -> [u64; 4] {
    [a[at], a[at + 1], a[at + 2], a[at + 3]]
}

/// Compare a remainder with half of its divisor.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn side<const N: usize>(rem: [u64; N], divisor: &[u64; N]) -> Ordering {
    let (twice, carry) = limbs::double(rem, false);
    let (gap, below) = sub(twice, *divisor, false);
    let (below, equal) = (!carry & below, !carry & is_zero(&gap));
    if below {
        Ordering::Less
    } else if equal {
        Ordering::Equal
    } else {
        Ordering::Greater
    }
}

/// Round a quotient away from zero if the discarded part requires it.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn finish<const N: usize>(
    neg: bool,
    q: [u64; N],
    lost: bool,
    half: Ordering,
    mode: Rounding,
) -> Result<[u64; N], ConversionError> {
    // Random digits make the direction unpredictable, so avoid a branch.
    let (below, tie) = (
        matches!(half, Ordering::Less),
        matches!(half, Ordering::Equal),
    );
    let up = lost & limbs::increments(neg, &q, below, tie, mode);
    match add(q, [0; N], up) {
        (q, false) => Ok(q),
        _ => Err(ConversionError::Range),
    }
}

/// Reject a value of more than N limbs.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn whole<const N: usize>(m: ([u64; N], [u64; N])) -> Result<[u64; N], ConversionError> {
    if is_zero(&m.1) {
        Ok(m.0)
    } else {
        Err(ConversionError::Range)
    }
}

/// Use a native product if the destination and divisor prove that a
/// wider product cannot fit. The caller checks the final signed range.
/// For a destination with maximum magnitude L and divisor d, any
/// representable result requires |a b| < (L + 1) d.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn compact_product(
    a: i128,
    b: i128,
    d: u128,
    mode: Rounding,
) -> Result<i128, ConversionError> {
    let neg = (a < 0) ^ (b < 0);
    let Some(m) = a.unsigned_abs().checked_mul(b.unsigned_abs()) else {
        return Err(ConversionError::Range);
    };
    if m <= u64::MAX as u128 && d <= u64::MAX as u128 {
        // The compiler divides a word by a constant with one multiplication.
        let (m, d) = (m as u64, d as u64);
        let (q, rem) = (m / d, m % d);
        return match finish(neg, [q], rem != 0, side([rem], &[d]), mode) {
            Ok([q]) => super::signed(q as u128, neg),
            Err(e) => Err(e),
        };
    }
    match crate::midpoint::rounded_div(m, d, neg, mode) {
        Some(q) => super::signed(q, neg),
        None => Err(ConversionError::Range),
    }
}

/// Round a × b × 10^-places, where the shift was made for the same places.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn product<const N: usize>(
    neg: bool,
    a: [u64; N],
    b: [u64; N],
    places: i32,
    shift: &Shift<N>,
    mode: Rounding,
) -> Result<[u64; N], ConversionError> {
    let m = mul(a, b);
    match shift {
        Shift::None => whole(m),
        Shift::Drop(d) => {
            if !sub(m.1, d.power, false).1 {
                return Err(ConversionError::Range);
            }
            if is_zero(&m.1) && is_word(&m.0) && is_word(&d.power) {
                // The compiler turns this into a multiplication.
                let (n, d) = (m.0[0], d.power[0]);
                let (q, rem) = (n / d, n % d);
                let half = side([rem], &[d]);
                return finish(neg, word(q), rem != 0, half, mode);
            }
            let (q, rem) = divide_fixed_power(m, d);
            finish(neg, q, !is_zero(&rem), side(rem, &d.scaled), mode)
        }
        Shift::Raise(f) => match whole(m) {
            Ok(m) => whole(mul(m, *f)),
            Err(e) => Err(e),
        },
        Shift::FarDrop => far_product(neg, m, places, mode),
        // Even one unit exceeds N limbs.
        Shift::FarRaise if is_zero(&m.0) && is_zero(&m.1) => Ok([0; N]),
        Shift::FarRaise => Err(ConversionError::Range),
    }
}

/// Drop more places than the power of ten for N limbs. Each operand is at
/// most 2^(64 N - 1).
#[cold]
#[inline(never)]
const fn far_product<const N: usize>(
    neg: bool,
    m: ([u64; N], [u64; N]),
    places: i32,
    mode: Rounding,
) -> Result<[u64; N], ConversionError> {
    let m = wide(m);
    let (q, lost, side) = if places > 154 {
        // The product is below 2^510, which is less than half of 10^155.
        ([0; 8], !is_zero(&m), Ordering::Less)
    } else {
        long(m, ten_limbs(places as u32))
    };
    let (mut z, mut i) = ([0; N], 0);
    while i < N {
        z[i] = q[i];
        i += 1;
    }
    finish(neg, z, lost, side, mode)
}

/// The shared table of powers through 10^154.
const fn ten_limbs(n: u32) -> [u64; 8] {
    power(n as usize).into_limbs()
}

/// Quotient of eight limbs, whether it is inexact, and the discarded part
/// relative to half a unit.
const fn long(m: [u64; 8], d: [u64; 8]) -> ([u64; 8], bool, Ordering) {
    if is_zero(&half(m, 4)) && is_zero(&half(d, 4)) && m[2] | m[3] | d[2] | d[3] == 0 {
        let (n, d) = (pair(m), pair(d));
        let (q, rem) = (n / d, n % d);
        return (unpair(q), rem != 0, crate::midpoint::compare_half(rem, d));
    }
    let (lo, hi, e) = (half(m, 0), half(m, 4), half(d, 0));
    if is_zero(&half(d, 4)) && sub(hi, e, false).1 {
        let z = divide((lo, hi), e);
        let q = wide((z.quotient, [0; 4]));
        return (q, !is_zero(&z.rem), side(z.rem, &z.divisor));
    }
    let z = divide((m, [0; 8]), d);
    (z.quotient, !is_zero(&z.rem), side(z.rem, &z.divisor))
}

/// Round a × 10^-places / b.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn quotient<const N: usize>(
    neg: bool,
    a: [u64; N],
    b: [u64; N],
    places: i32,
    shift: &Shift<N>,
    mode: Rounding,
) -> Result<[u64; N], ConversionError> {
    if is_zero(&b) {
        return Err(ConversionError::DivisionByZero);
    }
    if is_zero(&a) {
        return Ok(a);
    }
    match shift {
        Shift::None => native(neg, (a, [0; N]), b, mode),
        Shift::Raise(f) => native(neg, mul(a, *f), b, mode),
        Shift::Drop(d) => {
            let d = mul(b, d.power);
            if is_zero(&d.1) {
                return native(neg, (a, [0; N]), d.0, mode);
            }
            // The divisor exceeds N limbs, and the dividend is at most half
            // of that. Equality would need a power of two.
            finish(neg, [0; N], true, Ordering::Less, mode)
        }
        Shift::FarDrop => finish(neg, [0; N], true, Ordering::Less, mode),
        Shift::FarRaise => far_quotient(neg, a, b, places, mode),
    }
}

/// Round a × 10^-places for a runtime number of places, which can be
/// negative. Without a rounding mode the result must be exact.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn rescaled<const N: usize>(
    neg: bool,
    a: [u64; N],
    places: i64,
    mode: Option<Rounding>,
) -> Result<[u64; N], ConversionError>
where
    Limbs: Tables<N>,
{
    if places == 0 || is_zero(&a) {
        return Ok(a);
    }
    let far = places.unsigned_abs() >= Limbs::DIVISORS.len() as u64;
    let k = if far {
        0
    } else {
        places.unsigned_abs() as usize
    };
    if places < 0 {
        // Even one unit exceeds N limbs if the power does.
        return if far {
            Err(ConversionError::Range)
        } else {
            whole(mul(a, Limbs::DIVISORS[k].power))
        };
    }
    let (q, lost, half) = if far {
        // The power is above 2^(64 N), and the coefficient at most half that.
        ([0; N], true, Ordering::Less)
    } else if N > 1 && k < 20 && is_word(&a) {
        // Short coefficients take one step at every width.
        let d = &<Limbs as Tables<1>>::DIVISORS[k];
        let ([q], rem) = divide_power(([a[0]], [0]), d);
        (word(q), rem[0] != 0, side(rem, &d.scaled))
    } else {
        let d = &Limbs::DIVISORS[k];
        let (q, rem) = divide_power((a, [0; N]), d);
        (q, !is_zero(&rem), side(rem, &d.scaled))
    };
    match mode {
        _ if !lost => Ok(q),
        Some(mode) => finish(neg, q, true, half, mode),
        None => Err(ConversionError::Inexact),
    }
}

/// Round m × 10^-places for up to 2N limbs and a positive number of places.
/// A tail adds a positive fraction below one to m.
/// None if the power is not in the table, or the quotient exceeds N limbs.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn narrowed<const N: usize>(
    neg: bool,
    m: limbs::Pair<N>,
    tail: bool,
    places: i64,
    mode: Rounding,
) -> Option<([u64; N], bool)>
where
    Limbs: Tables<N>,
{
    if places <= 0 || places >= Limbs::DIVISORS.len() as i64 {
        return None;
    }
    let d = &Limbs::DIVISORS[places as usize];
    if !sub(m.1, d.power, false).1 {
        return None;
    }
    let (q, rem) = divide_power(m, d);
    let lost = tail || !is_zero(&rem);
    let half = match side(rem, &d.scaled) {
        Ordering::Equal if tail => Ordering::Greater,
        half => half,
    };
    match finish(neg, q, lost, half, mode) {
        Ok(q) => Some((q, lost)),
        Err(_) => None,
    }
}

/// The same in the narrowest width.
pub(crate) const fn narrowed_value(
    v: &Value,
    places: i64,
    mode: Rounding,
) -> Option<([u64; 4], bool)> {
    let [a, b, c, d, e, f, g, h] = v.m.into_limbs();
    if e | f | g | h == 0
        && let Some(([a, b], lost)) = narrowed(v.neg, ([a, b], [c, d]), v.tail, places, mode)
    {
        return Some(([a, b, 0, 0], lost));
    }
    narrowed(v.neg, ([a, b, c, d], [e, f, g, h]), v.tail, places, mode)
}

/// Round to a multiple of 10^places, for a positive number of places.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn coarsened<const N: usize>(
    neg: bool,
    a: [u64; N],
    places: i64,
    mode: Rounding,
) -> Result<[u64; N], ConversionError>
where
    Limbs: Tables<N>,
{
    match rescaled(neg, a, places, Some(mode)) {
        Ok(q) => rescaled(neg, q, -places, None),
        Err(e) => Err(e),
    }
}

/// Round (a × b + c × 10^S) × 10^-S, where the shift drops S places. Return
/// the sign with the magnitude. None if S is negative or 10^S exceeds N
/// limbs. One limb is too narrow for the sum.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn fused<const N: usize>(
    (neg, a, b): (bool, [u64; N], [u64; N]),
    (minus, c): (bool, [u64; N]),
    shift: &Shift<N>,
    mode: Rounding,
) -> Option<(bool, Result<[u64; N], ConversionError>)> {
    let c = match shift {
        Shift::None => (c, [0; N]),
        Shift::Drop(d) => mul(c, d.power),
        _ => return None,
    };
    summed((neg, mul(a, b)), (minus, c), shift, mode)
}

/// Round (m + c) × 10^-S for two products, as in [`fused`].
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn summed<const N: usize>(
    (neg, m): (bool, limbs::Pair<N>),
    (minus, c): (bool, limbs::Pair<N>),
    shift: &Shift<N>,
    mode: Rounding,
) -> Option<(bool, Result<[u64; N], ConversionError>)> {
    const { assert!(N > 1) };
    let (lo, hi, negative) = limbs::accumulate(m, c, neg != minus);
    let neg = neg != negative;
    let z = match shift {
        Shift::Drop(d) if is_zero(&hi) && is_word(&lo) && is_word(&d.power) => {
            // The compiler turns this into a multiplication.
            let (n, d) = (lo[0], d.power[0]);
            let rem = n % d;
            finish(neg, word(n / d), rem != 0, side([rem], &[d]), mode)
        }
        Shift::Drop(d) if sub(hi, d.power, false).1 => {
            let (q, rem) = divide_power((lo, hi), d);
            finish(neg, q, !is_zero(&rem), side(rem, &d.scaled), mode)
        }
        Shift::Drop(_) => Err(ConversionError::Range),
        Shift::None => whole((lo, hi)),
        _ => return None,
    };
    Some((neg, z))
}

/// Square root of a coefficient, where the shift appends as many places as
/// the scale has. None if the radicand is not an integer of 2N limbs.
///
/// No root is halfway between two integers, because q² + q + 1/4 is not an
/// integer.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn root<const N: usize>(
    a: [u64; N],
    shift: &Shift<N>,
    mode: Rounding,
) -> Option<Result<[u64; N], ConversionError>> {
    let m = match shift {
        Shift::None => (a, [0; N]),
        Shift::Raise(f) => mul(a, *f),
        _ => return None,
    };
    if is_zero(&m.1) && is_word(&m.0) {
        // The machine root of one word is the fastest.
        let m = m.0[0];
        let q = if m <= u32::MAX as u64 {
            (m as u32).isqrt() as u64
        } else {
            m.isqrt()
        };
        let rem = m - q * q;
        let half = if rem > q {
            Ordering::Greater
        } else {
            Ordering::Less
        };
        return Some(finish(false, word(q), rem != 0, half, mode));
    }
    // Each limb of the root takes a step, so skip the leading zeros.
    let two = N == 2 || (N == 4 && m.0[N - 2] | m.0[N - 1] == 0);
    let q = if two && is_zero(&m.1) {
        let [q] = limbs::root(([m.0[0]], [m.0[1]]));
        word(q)
    } else if N == 4 && is_zero(&m.1) {
        let [a, b] = limbs::root(([m.0[0], m.0[1]], [m.0[2], m.0[3]]));
        let mut q = word(a);
        q[1] = b;
        q
    } else {
        limbs::root(m)
    };
    // The remainder is at most 2 q. It fits unless the root exceeds the
    // signed range, which no rounding can change.
    let rem = sub(m.0, limbs::mul_low(q, q), false).0;
    let half = if sub(q, rem, false).1 {
        Ordering::Greater
    } else {
        Ordering::Less
    };
    Some(finish(false, q, !is_zero(&rem), half, mode))
}

/// Divide 2N limbs by N, using machine division where it is faster. Return
/// the quotient, whether it is inexact, and the discarded part relative to
/// half a unit. The quotient must fit N limbs.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn quotient_parts<const N: usize>(
    m: ([u64; N], [u64; N]),
    d: [u64; N],
) -> Option<([u64; N], bool, Ordering)> {
    if N == 1 {
        let d = d[0];
        if m.1[0] >= d {
            return None;
        }
        let (q, rem) = limbs::divide_word(m.0[0], m.1[0], d);
        return Some((word(q), rem != 0, side([rem], &[d])));
    }
    if N == 2 && is_zero(&m.1) {
        let (n, b) = (pair(m.0), pair(d));
        let q = n / b;
        let rem = n - q * b;
        return Some((unpair(q), rem != 0, crate::midpoint::compare_half(rem, b)));
    }
    if !sub(m.1, d, false).1 {
        return None;
    }
    // Quantities are short. Wider types make this distinction in divide.
    let z = if N == 2 && is_word(&d) {
        limbs::divide_by_word(m, d[0])
    } else {
        divide(m, d)
    };
    Some((z.quotient, !is_zero(&z.rem), side(z.rem, &z.divisor)))
}

/// Divide 2N limbs by N and round.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn native<const N: usize>(
    neg: bool,
    m: ([u64; N], [u64; N]),
    d: [u64; N],
    mode: Rounding,
) -> Result<[u64; N], ConversionError> {
    match quotient_parts(m, d) {
        Some((q, lost, half)) => finish(neg, q, lost, half, mode),
        None => Err(ConversionError::Range),
    }
}

/// Append more places than the power of ten for N limbs. The quotient can
/// still fit if the divisor is large.
#[cold]
#[inline(never)]
const fn far_quotient<const N: usize>(
    neg: bool,
    a: [u64; N],
    b: [u64; N],
    places: i32,
    mode: Rounding,
) -> Result<[u64; N], ConversionError> {
    let (a, b) = (wide((a, [0; N])), wide((b, [0; N])));
    // Both scales are 16-bit integers, so that the sum cannot overflow.
    match ratio_limbs(neg, a, b, -places, Some(mode)) {
        Ok(q) => {
            let (mut z, mut i) = ([0; N], 0);
            while i < 8 {
                if i < N {
                    z[i] = q[i];
                } else if q[i] != 0 {
                    return Err(ConversionError::Range);
                }
                i += 1;
            }
            Ok(z)
        }
        Err(e) => Err(e),
    }
}

/// Multiply by a power of ten unless the result needs more than eight limbs.
const fn raise(m: [u64; 8], places: u32) -> Option<[u64; 8]> {
    if places == 0 {
        return Some(m);
    }
    if places > 154 {
        return None;
    }
    // Most scales fit one word, which avoids a full product.
    let (mut m, mut left) = (m, places);
    while left > 0 {
        let step = if left > 19 { 19 } else { left };
        let (next, carry) = limbs::scale(m, limbs::TEN[step as usize], 0);
        if carry != 0 {
            return None;
        }
        m = next;
        left -= step;
    }
    Some(m)
}

/// Round a × 10^places / b for nonzero operands. The numerator can be a full
/// product. If expanding it overflows, dividing by at most 2^255 cannot bring
/// it into range. If the denominator overflows, even 2^510 is below half a
/// unit. Without a rounding mode the quotient must be exact.
pub(super) const fn ratio_limbs(
    neg: bool,
    a: [u64; 8],
    b: [u64; 8],
    places: i32,
    mode: Option<Rounding>,
) -> Result<[u64; 8], ConversionError> {
    let up = if places > 0 { places as u32 } else { 0 };
    let down = if places < 0 { places.unsigned_abs() } else { 0 };
    let Some(n) = raise(a, up) else {
        return Err(ConversionError::Range);
    };
    let (q, lost, side) = match raise(b, down) {
        Some(d) => long(n, d),
        None => ([0; 8], true, Ordering::Less),
    };
    match mode {
        None if lost => Err(ConversionError::Inexact),
        None => Ok(q),
        Some(r) => finish(neg, q, lost, side, r),
    }
}

/// The ratio of two terms at the requested scale. The numerator can be a
/// full product of 510 bits. The denominator has at most 255.
pub(super) const fn ratio(
    a: Value,
    b: Value,
    out: i16,
    mode: Option<Rounding>,
) -> Result<Value, ConversionError> {
    if b.exact_zero() {
        return Err(ConversionError::DivisionByZero);
    }
    let e = -(out as i64);
    if a.exact_zero() {
        return Ok(Value::new(false, Wide::ZERO, e));
    }
    let neg = a.neg ^ b.neg;
    // The scales are sums of 16-bit integers.
    let places = (a.e - b.e - e) as i32;
    match ratio_limbs(neg, a.m.into_limbs(), b.m.into_limbs(), places, mode) {
        Ok(q) => Ok(Value::new(neg, Wide::from_limbs(q), e)),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests;
