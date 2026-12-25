//! Compare limb rounding with the general rounding and with the definition
//! over exact integers.

use core::cmp::Ordering;
use std::{sync::LazyLock, vec::Vec};

use ruint::Uint;

use super::{
    super::{
        Decoded, Fields, Kind, Rounding, Status,
        encoding::Format,
        kernel::{K32, K64, K96, K128, K256, Layout},
        wide::{Format256, SPEC},
    },
    Rounded, Unrounded, compact, resize, round, round_value, value,
};
use crate::bounded::{Value, Wide};

/// Room for three times 10^200.
type Big = Uint<704, 11>;

const MODES: [Rounding; 8] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::Down,
    Rounding::Up,
    Rounding::Floor,
    Rounding::Ceiling,
    Rounding::ZeroFiveUp,
];

/// Powers of ten below 2^704.
static POWERS: LazyLock<Vec<Big>> = LazyLock::new(|| {
    core::iter::successors(Some(Big::from(1)), |x| x.checked_mul(Big::from(10))).collect()
});

fn ten(n: i64) -> Big {
    *POWERS.get(n as usize).unwrap()
}

/// Digits of a nonzero number.
fn length(m: Big) -> i64 {
    POWERS.partition_point(|x| *x <= m) as i64
}

/// Sign, class, coefficient, exponent and flags.
type Outcome = (bool, Kind, Wide, i64, Status);

/// Round m + 1/3 with a tail, or m without one, by the definition.
fn exact(p: i64, emax: i64, v: Value, r: Rounding) -> Outcome {
    let (etiny, etop) = (2 - emax - p, emax + 1 - p);
    let m = v.m.to::<Big>();
    if m.is_zero() {
        let e = v.e.clamp(etiny, etop);
        let flags = if e == v.e {
            Status::EMPTY
        } else {
            Status::CLAMPED
        };
        return (v.neg, Kind::Finite, Wide::ZERO, e, flags);
    }
    let mut flags = Status::EMPTY;
    let top = v.e + length(m) - 1;
    if top < 1 - emax {
        flags |= Status::SUBNORMAL;
    }
    let mut e = v.e.max(top + 1 - p).max(etiny);
    if e > v.e {
        flags |= Status::ROUNDED;
    }
    // Any larger unit exceeds twice the magnitude as well.
    let unit = ten((e - v.e).min(200)) * Big::from(3);
    let (mut q, rem) = (m * Big::from(3) + Big::from(u8::from(v.tail))).div_rem(unit);
    if !rem.is_zero() {
        flags |= Status::INEXACT;
        if top < 1 - emax {
            flags |= Status::UNDERFLOW;
        }
        let half = (rem * Big::from(2)).cmp(&unit);
        let digit = (q % Big::from(10)).to::<u8>();
        let up = match r {
            Rounding::HalfEven => half.then((digit % 2).cmp(&0)) == Ordering::Greater,
            Rounding::HalfUp => half != Ordering::Less,
            Rounding::HalfDown => half == Ordering::Greater,
            Rounding::Down => false,
            Rounding::Up => true,
            Rounding::Floor => v.neg,
            Rounding::Ceiling => !v.neg,
            Rounding::ZeroFiveUp => digit == 0 || digit == 5,
        };
        q += Big::from(u8::from(up));
    }
    if q == ten(p) {
        q = ten(p - 1);
        e += 1;
    }
    if q.is_zero() {
        flags |= Status::CLAMPED;
    } else if e + length(q) - 1 > emax {
        flags |= Status::OVERFLOW | Status::INEXACT | Status::ROUNDED;
        let finite = match r {
            Rounding::Down | Rounding::ZeroFiveUp => true,
            Rounding::Floor => !v.neg,
            Rounding::Ceiling => v.neg,
            _ => false,
        };
        return if finite {
            let most = ten(p) - Big::from(1);
            (v.neg, Kind::Finite, most.to(), etop, flags)
        } else {
            (v.neg, Kind::Infinite, Wide::ZERO, 0, flags)
        };
    } else if e > etop {
        flags |= Status::CLAMPED;
        q *= ten(e - etop);
        e = etop;
    }
    (v.neg, Kind::Finite, q.to(), e, flags)
}

/// A result of the limb rounding, through the fields that it is encoded from.
fn outcome<const N: usize>((x, flags): (Rounded<N>, Status)) -> Outcome {
    if N < 4 {
        let x = Decoded::rounded(x);
        return (x.neg, x.kind, Wide::from(x.coeff), x.exp, flags);
    }
    let x = Fields::rounded(Rounded {
        coeff: resize(x.coeff),
        neg: x.neg,
        infinite: x.infinite,
        e: x.e,
    });
    (x.neg, x.kind, x.coeff.to(), x.exp, flags)
}

/// The general rounding of the same format.
fn general<T: Layout<N>, const N: usize>(v: Value, r: Rounding) -> Outcome {
    if N < 4 {
        let format = Format {
            bits: T::K,
            exponent_bits: T::W,
            p: T::P,
            emax: T::EMAX,
        };
        let (x, flags) = format.round(v, r);
        return (x.neg, x.kind, Wide::from(x.coeff), x.exp, flags);
    }
    assert_eq!((T::P, T::EMAX), (SPEC.p, SPEC.emax));
    let (x, flags) = Format256.round(v, r);
    (x.neg, x.kind, x.coeff.to(), x.exp, flags)
}

/// Check every entry point that takes the value. The short paths may decline
/// only next to the exponent limits.
fn check<T: Layout<N>, const N: usize>(v: Value, r: Rounding) -> Outcome {
    let want = exact(T::P as i64, T::EMAX, v, r);
    assert_eq!(general::<T, N>(v, r), want, "{v:?} {r:?}");
    assert_eq!(outcome(round_value::<T, N>(&v, r)), want, "{v:?} {r:?}");
    let near = !(1 - T::EMAX..T::EMAX + 1 - T::P as i64).contains(&want.3);
    let short = |z: Option<(Rounded<N>, Status)>| match z {
        Some(z) => assert_eq!(outcome(z), want, "{v:?} {r:?}"),
        None => assert!(near || want.1 == Kind::Infinite, "{v:?} {r:?}"),
    };
    short(value::<T, N>(&v, r));
    let Value { neg, m, e, tail } = v;
    if let Ok(m) = m.try_into()
        && !tail
    {
        short(compact::<T, N>(neg, m, e, r));
    }
    if m.bit_len() <= 128 * N {
        let limbs = m.into_limbs();
        let (lo, hi) = limbs.split_at(N);
        let m = (lo.try_into().unwrap(), resize::<8, N>(resize_slice(hi)));
        let x = Unrounded { neg, m, e, tail };
        assert_eq!(outcome(round::<T, T, N, N>(x, r)), want, "{v:?} {r:?}");
    }
    want
}

/// Extend with zeros.
fn resize_slice(a: &[u64]) -> [u64; 8] {
    core::array::from_fn(|i| a.get(i).copied().unwrap_or(0))
}

/// Quotients at both ends of the precision with every kind of remainder, for
/// each number of places. The exponents put the result next to both limits.
fn rounds<T: Layout<N>, const N: usize>() {
    let (p, one) = (T::P as i64, Big::from(1));
    let (etiny, etop) = (2 - T::EMAX - p, T::EMAX + 1 - p);
    let mut quotients: Vec<Big> = [0, 1, 4, 5, 10, 25, 99].map(Big::from).into();
    quotients.extend([p - 1, p, p + 1].map(ten));
    quotients.extend([p - 1, p].map(|n| ten(n) - one));
    quotients.extend([ten(p) - Big::from(2), ten(p - 1) + Big::from(5)]);
    quotients.push(ten(p) / Big::from(7));
    let units = [
        0,
        etiny - 1,
        etiny,
        etiny + 1,
        // Around the smallest exponent at which every coefficient is normal.
        -T::EMAX,
        1 - T::EMAX,
        etiny + p,
        etop - p,
        etop - 1,
        etop,
        etop + 1,
        etop + p - 1,
        etop + p,
    ];
    let (mut count, mut seen) = (0u64, Status::EMPTY);
    for places in 0..=154 {
        let unit = ten(places);
        let half = unit / Big::from(2);
        let mut parts = std::vec![Big::ZERO];
        if places > 0 {
            parts.extend([one, half - one, half, half + one, unit - one]);
        }
        // The low limbs of the remainder, or of its distance from half a
        // unit, are zero.
        for bits in [64, 128, 256] {
            let gap = one << (bits - 1);
            if half > gap {
                parts.extend([gap << 1, half + gap, half - gap]);
            }
        }
        for q in &quotients {
            for part in &parts {
                let m = *q * unit + part;
                if m.bit_len() > 512 {
                    continue;
                }
                for at in units {
                    for (i, r) in MODES.into_iter().enumerate() {
                        for tail in [false, true] {
                            count += 1;
                            // Without optimization, take a sample of the cuts.
                            if cfg!(debug_assertions) && places > 0 && !count.is_multiple_of(101) {
                                continue;
                            }
                            let e = at - places;
                            let cuts = !m.is_zero() && (e < etiny || length(m) > p);
                            if tail && !cuts {
                                continue;
                            }
                            let neg = ((count + i as u64) / 3).is_multiple_of(2);
                            let mut v = Value::new(neg, m.to(), e);
                            v.tail = tail;
                            seen |= check::<T, N>(v, r).4;
                        }
                    }
                }
            }
        }
    }
    assert!(
        seen.contains(Status::OVERFLOW | Status::UNDERFLOW | Status::CLAMPED | Status::SUBNORMAL)
    );
}

/// Cuts far beyond the length of the magnitude, and distant exponents.
fn vanishes<T: Layout<N>, const N: usize>() {
    let (p, far) = (T::P as i64, i64::MAX >> 1);
    let etiny = 2 - T::EMAX - p;
    for places in 0..=154 {
        for m in [ten(places), ten(places) * Big::from(5) - Big::from(1)] {
            if m.bit_len() > 512 {
                continue;
            }
            for r in MODES {
                for e in (1..320).step_by(3).map(|n| etiny - n).chain([-far, far]) {
                    for tail in [false, e < 0] {
                        let mut v = Value::new(e % 2 == 0, m.to(), e);
                        v.tail = tail;
                        if cfg!(debug_assertions) && e % 5 != 0 {
                            continue;
                        }
                        check::<T, N>(v, r);
                    }
                }
            }
        }
    }
}

/// Lengths, bit patterns and exponents without a fixed structure.
fn scattered<T: Layout<N>, const N: usize>() {
    let mut seed = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let p = T::P as i64;
    let limits = [0, 2 - T::EMAX - p, 1 - T::EMAX, T::EMAX + 1 - p, T::EMAX];
    for _ in 0..if cfg!(debug_assertions) {
        5_000
    } else {
        100_000
    } {
        let mut m = Wide::from_limbs(core::array::from_fn(|_| match next() % 8 {
            0 => u64::MAX,
            1 => 0,
            _ => next(),
        }));
        m >>= (next() % 513) as usize;
        let limit = limits.into_iter().nth((next() % 5) as usize).unwrap();
        let len = if m.is_zero() { 1 } else { length(m.to()) };
        let e = limit - len + p + (next() % 7) as i64 - 3;
        let mut v = Value::new(next() % 2 == 0, m, e);
        v.tail = next() % 2 == 0 && !m.is_zero() && (len > p || e < 2 - T::EMAX - p);
        for r in MODES {
            check::<T, N>(v, r);
        }
    }
}

macro_rules! layouts {
    ($($name:ident $layout:ident;)+) => {$(
        mod $name {
            use super::{$layout, rounds, scattered, vanishes};

            #[test]
            fn rounds_once() {
                rounds::<$layout, _>();
            }

            #[test]
            fn far_below_the_least_unit() {
                vanishes::<$layout, _>();
            }

            #[test]
            fn random_numbers() {
                scattered::<$layout, _>();
            }
        }
    )+};
}
layouts! {
    decimal32 K32;
    decimal64 K64;
    decimal96 K96;
    decimal128 K128;
    decimal256 K256;
}
