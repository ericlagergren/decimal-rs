use core::cmp::Ordering;

use ruint::aliases::U1024;

use super::{Shift, coarsened, fused, narrowed, product, quotient, rescaled, root};
use crate::{
    ConversionError, Rounding,
    limbs::{Limbs, Tables},
};

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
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

fn check_rescaled<const N: usize>()
where
    Limbs: Tables<N>,
{
    let mut state = 3 * N as u64;
    for places in (-90..=90).chain([i64::MIN, -1 << 32, 1 << 32, i64::MAX]) {
        // Every power beyond the tables behaves like this one.
        let ten = U1024::from(10).pow(U1024::from(places.unsigned_abs().min(100)));
        let one = U1024::from(1);
        let (up, down) = if places < 0 { (ten, one) } else { (one, ten) };
        for i in 0..400 {
            let mut a = magnitude::<N>(&mut state);
            if i % 5 == 0 && wide(a) >= down {
                // An exact multiple or an exact half.
                let half = if i % 2 == 0 { down >> 1 } else { U1024::ZERO };
                let m = wide(a) / down * down;
                let m = if m >= down { m - half } else { m };
                a.copy_from_slice(&m.as_limbs()[..N]);
            }
            let (neg, mode) = (i % 2 == 0, MODES[i / 2 % 8]);
            let want = reference::<N>(neg, wide(a) * up, down, mode);
            let z = rescaled(neg, a, places, Some(mode)).map(wide);
            assert_eq!(z, want, "{a:?} / 10^{places} {mode:?}");
            let z = rescaled(neg, a, places, None).map(wide);
            if (wide(a) * up % down).is_zero() {
                assert_eq!(z, want, "{a:?} / 10^{places}");
            } else {
                assert_eq!(z, Err(ConversionError::Inexact), "{a:?} / 10^{places}");
            }
            if places > 0 {
                let z = coarsened(neg, a, places, mode).map(wide);
                let want = want.unwrap() * down;
                let want = if want.bit_len() > 64 * N {
                    Err(ConversionError::Range)
                } else {
                    Ok(want)
                };
                assert_eq!(z, want, "{a:?} to 10^{places} {mode:?}");
            }
        }
    }
}

#[test]
fn rescaling_matches_ruint() {
    check_rescaled::<1>();
    check_rescaled::<2>();
    check_rescaled::<4>();
}

fn check_fused<const N: usize>() {
    let mut state = 9 * N as u64;
    for places in -2..=80 {
        let shift = Shift::<N>::new(places);
        let ten = U1024::from(10).pow(U1024::from(places.unsigned_abs()));
        let covered = places >= 0 && ten.bit_len() <= 64 * N;
        for i in 0..800 {
            let (a, b) = (magnitude::<N>(&mut state), magnitude::<N>(&mut state));
            let mut c = magnitude::<N>(&mut state);
            let p = wide(a) * wide(b);
            if i % 3 == 0 && (p / ten).bit_len() < 64 * N {
                // Cancel the product down to its discarded digits.
                c.copy_from_slice(&(p / ten).as_limbs()[..N]);
            }
            let (neg, minus) = (i % 2 == 0, i / 2 % 2 == 0);
            let mode = MODES[i / 4 % 8];
            let z = fused((neg, a, b), (minus, c), &shift, mode);
            assert_eq!(z.is_some(), covered);
            let Some((sign, z)) = z else { continue };
            let q = wide(c) * ten;
            let (m, want) = if neg == minus {
                (p + q, neg)
            } else if p < q {
                (q - p, minus)
            } else {
                (p - q, neg)
            };
            assert_eq!(sign, want, "{a:?} × {b:?} + {c:?} × 10^{places}");
            let want = reference::<N>(want, m, ten, mode);
            assert_eq!(z.map(wide), want, "{a:?} × {b:?} + {c:?} × 10^{places}");
        }
    }
}

#[test]
fn fusing_matches_ruint() {
    check_fused::<2>();
    check_fused::<4>();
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

/// A tail is a fraction of the last digit, so scale it by an odd number.
fn check_narrowed<const N: usize>()
where
    Limbs: Tables<N>,
{
    let mut state = 7 * N as u64;
    for places in -2..=80 {
        let ten = U1024::from(10).pow(U1024::from(places.max(0) as u64));
        for i in 0..600 {
            let mut m = (magnitude::<N>(&mut state), magnitude::<N>(&mut state));
            if i % 3 == 0 {
                // An exact multiple or an exact half of a small quotient.
                let half = if i % 2 == 0 { ten >> 1 } else { U1024::ZERO };
                let z = wide(m.0) / U1024::from(10) * ten + half;
                if z.bit_len() > 128 * N {
                    continue;
                }
                m.0.copy_from_slice(&z.as_limbs()[..N]);
                m.1.copy_from_slice(&z.as_limbs()[N..2 * N]);
            }
            let (neg, tail) = (i % 2 == 0, i / 2 % 2 == 0);
            let mode = MODES[i / 4 % 8];
            let n = wide(m.0) + (wide(m.1) << (64 * N));
            let seven = U1024::from(7);
            let want = reference::<N>(neg, n * seven + U1024::from(tail), ten * seven, mode);
            let z = narrowed(neg, m, tail, places, mode);
            if places <= 0 || ten.bit_len() > 64 * N {
                assert!(z.is_none());
                continue;
            }
            let lost = tail || !(n % ten).is_zero();
            let want = want.ok().map(|q| (q, lost));
            assert_eq!(
                z.map(|(q, lost)| (wide(q), lost)),
                want,
                "{m:?} {tail} {places}"
            );
        }
    }
}

#[test]
fn narrowing_matches_ruint() {
    check_narrowed::<1>();
    check_narrowed::<2>();
    check_narrowed::<4>();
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
