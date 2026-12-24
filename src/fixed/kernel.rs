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
        self, Divisor, add, divide, divide_power, is_word, is_zero, mul, pair, sub, unpair, word,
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
    if !carry && below {
        Ordering::Less
    } else if !carry && is_zero(&gap) {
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
    let up = lost && mode.increment(neg, limbs::last_digit(&q), half);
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
            let (q, rem) = divide_power(m, d);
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

/// Divide 2N limbs by N, using machine division where it is faster.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn native<const N: usize>(
    neg: bool,
    m: ([u64; N], [u64; N]),
    d: [u64; N],
    mode: Rounding,
) -> Result<[u64; N], ConversionError> {
    if N == 1 {
        let (n, d) = ((m.1[0] as u128) << 64 | m.0[0] as u128, d[0]);
        if m.1[0] >= d {
            return Err(ConversionError::Range);
        }
        let q = (n / d as u128) as u64;
        let rem = m.0[0].wrapping_sub(q.wrapping_mul(d));
        return finish(neg, word(q), rem != 0, side([rem], &[d]), mode);
    }
    if N == 2 && is_zero(&m.1) {
        let (n, b) = (pair(m.0), pair(d));
        let q = n / b;
        let rem = n - q * b;
        let half = crate::midpoint::compare_half(rem, b);
        return finish(neg, unpair(q), rem != 0, half, mode);
    }
    if !sub(m.1, d, false).1 {
        return Err(ConversionError::Range);
    }
    let z = divide(m, d);
    finish(
        neg,
        z.quotient,
        !is_zero(&z.rem),
        side(z.rem, &z.divisor),
        mode,
    )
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
mod tests {
    use core::cmp::Ordering;

    use ruint::aliases::U1024;

    use super::{Shift, product, quotient, root};
    use crate::{ConversionError, Rounding};

    const MODES: [Rounding; 8] = [
        Rounding::HalfEven,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::Up,
        Rounding::Down,
        Rounding::Floor,
        Rounding::Ceiling,
        Rounding::ZeroFiveUp,
    ];

    fn next(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(0xd134_2543_de82_ef95).wrapping_add(1);
        *state ^ (*state >> 29)
    }

    /// Magnitudes of every length up to 2^(64 N - 1), including the endpoint.
    fn magnitude<const N: usize>(state: &mut u64) -> [u64; N] {
        let mut z = core::array::from_fn(|_| next(state));
        let bits = 64 * N as u32;
        let drop = next(state) as u32 % (bits + 7);
        if drop >= bits {
            z = [0; N];
            z[N - 1] = 1 << 63;
        } else {
            for (i, limb) in z.iter_mut().enumerate() {
                let kept = (bits - 1 - drop).saturating_sub(64 * i as u32).min(64);
                *limb &= u64::MAX.checked_shr(64 - kept).unwrap_or(0);
            }
        }
        z
    }

    fn wide<const N: usize>(a: [u64; N]) -> U1024 {
        U1024::from_limbs_slice(&a)
    }

    /// Round n / d in 1024 bits, then check the range.
    fn reference<const N: usize>(
        neg: bool,
        n: U1024,
        d: U1024,
        mode: Rounding,
    ) -> Result<U1024, ConversionError> {
        let (q, rem) = n.div_rem(d);
        let half = rem.cmp(&(d - rem));
        let last = (q % U1024::from(10)).to::<u8>();
        let up = !rem.is_zero() && mode.increment(neg, last, half);
        let q = q + U1024::from(up);
        if q.bit_len() > 64 * N {
            return Err(ConversionError::Range);
        }
        Ok(q)
    }

    fn check<const N: usize>() {
        let mut state = N as u64;
        // Every width has its first far power within this range.
        for places in -80..=160 {
            let shift = Shift::<N>::new(places);
            let ten = U1024::from(10).pow(U1024::from(places.unsigned_abs()));
            let (up, down) = if places < 0 {
                (ten, U1024::from(1))
            } else {
                (U1024::from(1), ten)
            };
            for i in 0..400 {
                let (a, b) = (magnitude::<N>(&mut state), magnitude::<N>(&mut state));
                let (neg, mode) = (i % 2 == 0, MODES[i / 2 % 8]);
                let (x, y) = (wide(a), wide(b));
                let z = product(neg, a, b, places, &shift, mode).map(wide);
                let want = reference::<N>(neg, x * y * up, down, mode);
                assert_eq!(z, want, "{a:?} × {b:?} / 10^{places} {mode:?}");
                let z = quotient(neg, a, b, places, &shift, mode).map(wide);
                let want = if y.is_zero() {
                    Err(ConversionError::DivisionByZero)
                } else {
                    reference::<N>(neg, x * up, y * down, mode)
                };
                assert_eq!(z, want, "{a:?} / {b:?} / 10^{places} {mode:?}");
            }
        }
    }

    #[test]
    fn rounding_matches_ruint() {
        check::<1>();
        check::<2>();
        check::<4>();
    }

    /// The rounded root r of m satisfies (r - 1)² < m < (r + 1)², and the
    /// direction decides which of its neighbors remain.
    fn check_root<const N: usize>() {
        let mut state = 5 * N as u64;
        let one = U1024::from(1);
        for places in [0, 1, 2, 5, 18, 19 * N as i32] {
            let shift = Shift::<N>::new(-places);
            let ten = U1024::from(10).pow(U1024::from(places));
            for i in 0..4_000 {
                let mut a = magnitude::<N>(&mut state);
                if i % 3 == 0 {
                    // The square of a number of half the length.
                    let q = wide(a) >> (32 * N);
                    a.copy_from_slice(&(q * q).as_limbs()[..N]);
                }
                if wide(a).is_zero() {
                    continue;
                }
                let m = wide(a) * ten;
                let z = |mode| root(a, &shift, mode).unwrap().map(wide);
                let q = z(Rounding::Down).unwrap();
                if q.bit_len() == 64 * N {
                    // Out of range for every signed type.
                    continue;
                }
                assert!(q * q <= m && m < (q + one) * (q + one), "{m}");
                let up = if q * q == m { q } else { q + one };
                assert_eq!(z(Rounding::Up).unwrap(), up, "{m}");
                // No root is a tie, since 4 m is not an odd square.
                let above = U1024::from(4) * m > (q + q + one) * (q + q + one);
                let near = if above { q + one } else { q };
                assert_eq!(z(Rounding::HalfEven).unwrap(), near, "{m}");
                assert_eq!(z(Rounding::HalfUp).unwrap(), near, "{m}");
            }
        }
    }

    #[test]
    fn roots_match_ruint() {
        check_root::<1>();
        check_root::<2>();
        check_root::<4>();
    }

    /// Exact halves at both parities, which random operands rarely reach.
    #[test]
    fn ties() {
        let shift = Shift::<2>::new(1);
        for (a, want) in [(5, 0), (15, 2), (25, 2), (35, 4)] {
            let z = product(false, [a, 0], [1, 0], 1, &shift, Rounding::HalfEven);
            assert_eq!(z, Ok([want, 0]));
            let z = quotient(false, [a, 0], [1, 0], 1, &shift, Rounding::HalfEven);
            assert_eq!(z, Ok([want, 0]));
        }
        assert_eq!(super::side([5], &[10]), Ordering::Equal);
    }
}
