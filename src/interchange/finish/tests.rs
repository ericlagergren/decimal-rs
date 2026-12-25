//! Compare limb rounding with the reference model and with the general
//! rounding.

use super::{
    super::{
        Decoded, Fields, Kind, Rounding, Status,
        encoding::Format,
        kernel::{K32, K64, K96, K128, K256, Layout},
        narrow::tests::coefficients,
        reference::{self, Answer, Exact, MODES, Number},
        wide::{Format256, SPEC},
    },
    Rounded, Unrounded, compact, round, round_value, shortened, value,
};
use crate::{
    bounded::{Value, Wide, digits},
    traits::integer::extend,
};

/// Integers with room for every product with a power of ten below.
type Big = ruint::Uint<1024, 16>;
type Model = reference::Model<1024, 16>;

/// One or two limbs in the form of the reference.
fn narrow((x, flags): (Decoded, Status)) -> Answer {
    (x.into(), flags)
}

/// Four limbs in the form of the reference.
fn wide((x, flags): (Fields, Status)) -> Answer {
    let x = match x.kind {
        Kind::Finite => Number::finite(x.neg, x.coeff.to(), x.exp),
        Kind::Infinite => Number::Infinite { neg: x.neg },
        _ => panic!("rounding gives a number"),
    };
    (x, flags)
}

/// A result of the limb rounding, through the fields that it is encoded from.
fn outcome<const N: usize>((x, flags): (Rounded<N>, Status)) -> Answer {
    if N < 4 {
        narrow((Decoded::rounded(x), flags))
    } else {
        wide((Fields::rounded(x), flags))
    }
}

/// The general rounding of the same format.
fn general<T: Layout<N>, const N: usize>(v: Value, r: Rounding) -> Answer {
    if N < 4 {
        let format = Format {
            bits: T::K,
            exponent_bits: T::W,
            p: T::P,
            emax: T::EMAX,
        };
        return narrow(format.round(v, r));
    }
    assert_eq!((T::P, T::EMAX), (SPEC.p, SPEC.emax));
    wide(Format256.round(v, r))
}

/// Check every entry point that takes the value, and return the flags. The
/// short paths may decline only next to the exponent limits.
fn check<T: Layout<N>, const N: usize>(model: &Model, v: Value, r: Rounding) -> Status {
    let exact = Exact {
        neg: v.neg,
        coeff: Big::from(v.m),
        exp: v.e,
        tail: v.tail,
    };
    let want = model.finish(exact, v.e, r);
    assert_eq!(general::<T, N>(v, r), want, "{v:?} {r:?}");
    assert_eq!(outcome(round_value::<T, N>(&v, r)), want, "{v:?} {r:?}");
    let got = if N < 4 {
        narrow(Decoded::round_value::<T, N>(&v, r))
    } else {
        wide(Fields::round_value::<T, N>(&v, r))
    };
    assert_eq!(got, want, "{v:?} {r:?}");
    let near = match want.0 {
        Number::Finite { exp, .. } => !(model.emin()..model.etop()).contains(&exp),
        _ => true,
    };
    let short = |z: Option<(Rounded<N>, Status)>| match z {
        Some(z) => assert_eq!(outcome(z), want, "{v:?} {r:?}"),
        None => assert!(near, "{v:?} {r:?}"),
    };
    let Value { neg, m, e, tail } = v;
    if N < 4 {
        short(value::<T, N>(&v, r));
    } else if digits(m) > model.p {
        let [a, b, c, d, high @ ..] = m.into_limbs();
        let m = ([a, b, c, d], high);
        short(shortened::<T, K256, N, 4>(Unrounded { neg, m, e, tail }, r));
    }
    if let Ok(m) = m.try_into()
        && !tail
    {
        let got = if N < 4 {
            short(compact::<T, N>(neg, m, e, r));
            narrow(Decoded::round_short::<T, N>(neg, m, e, r))
        } else {
            wide(Fields::round_short::<T, N>(neg, m, e, r))
        };
        assert_eq!(got, want, "{v:?} {r:?}");
    }
    if m.bit_len() <= 128 * N {
        let limbs = m.into_limbs();
        let (lo, hi) = limbs.split_at(N);
        let hi = core::array::from_fn(|i| hi.get(i).copied().unwrap_or(0));
        let m = (lo.try_into().unwrap(), hi);
        let x = Unrounded { neg, m, e, tail };
        assert_eq!(outcome(round::<T, T, N, N>(x, r)), want, "{v:?} {r:?}");
    }
    want.1
}

/// The model of a layout.
fn model<T: Layout<N>, const N: usize>() -> Model {
    let model = Model::new(T::K as usize);
    assert_eq!((model.p, model.emax), (T::P as i64, T::EMAX));
    model
}

/// Quotients at both ends of the precision with every kind of remainder, for
/// each number of places. The exponents put the result next to both limits.
fn rounds<T: Layout<N>, const N: usize>() {
    let model = model::<T, N>();
    let ten = |n| model.ten(n);
    let (p, one) = (model.p, Big::from(1));
    let (etiny, etop) = (model.etiny(), model.etop());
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
                            let cuts = !m.is_zero() && (e < etiny || digits(m.to()) > p);
                            if tail && !cuts {
                                continue;
                            }
                            let neg = ((count + i as u64) / 3).is_multiple_of(2);
                            let mut v = Value::new(neg, m.to(), e);
                            v.tail = tail;
                            seen |= check::<T, N>(&model, v, r);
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
    let model = model::<T, N>();
    let (etiny, far) = (model.etiny(), i64::MAX >> 1);
    for places in 0..=154 {
        for m in [1, 5].map(|n| model.ten(places) * Big::from(n) - Big::from(n / 5)) {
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
                        check::<T, N>(&model, v, r);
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
    let model = model::<T, N>();
    let (p, etiny) = (model.p, model.etiny());
    let limits = [0, etiny, model.emin(), model.etop(), model.emax];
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
        let len = digits(m).max(1);
        let e = limit - len + p + (next() % 7) as i64 - 3;
        let mut v = Value::new(next() % 2 == 0, m, e);
        v.tail = next() % 2 == 0 && !m.is_zero() && (len > p || e < etiny);
        for r in MODES {
            check::<T, N>(&model, v, r);
        }
    }
}

/// Exact numbers of up to 38 digits around both exponent limits.
fn short<T: Layout<N>, const N: usize>() {
    let model = model::<T, N>();
    let ends = [0, model.etiny(), model.emin(), model.etop(), model.emax];
    let mut count = 0u64;
    for m in core::iter::once(0).chain(coefficients(37)) {
        for e in ends.into_iter().flat_map(|x| x - 40..=x + 3) {
            for r in MODES {
                for neg in [false, true] {
                    // Without optimization, take a sample.
                    count += 1;
                    if cfg!(debug_assertions) && !count.is_multiple_of(31) {
                        continue;
                    }
                    check::<T, N>(&model, Value::new(neg, extend(m), e), r);
                }
            }
        }
    }
}

/// Longer numbers, with and without a tail.
fn long<T: Layout<N>, const N: usize>() {
    let model = model::<T, N>();
    let ten = |n| model.ten(n).to::<Wide>();
    let mut values = std::vec![Wide::MAX >> 2, Wide::ONE << 128, Wide::ONE << 256];
    for k in 1..150 {
        let unit = ten(k);
        values.extend([
            unit,
            ten(k + 1) - Wide::ONE,
            unit + (unit >> 1),
            unit * Wide::from(25),
            ten(k + 1) - (ten((k - 16).max(0)) >> 1),
        ]);
    }
    let (etiny, etop) = (model.etiny(), model.etop());
    for m in values {
        let n = digits(m) - model.p;
        for e in [0, etiny - n - 1, etiny - n, etop - n - 1, etop - n] {
            for (i, r) in MODES.into_iter().enumerate() {
                for tail in [false, true] {
                    // A tail needs a digit to discard before it.
                    if tail && n < 1 {
                        continue;
                    }
                    let mut v = Value::new(i % 2 == 0, m, e);
                    v.tail = tail;
                    check::<T, N>(&model, v, r);
                }
            }
        }
    }
}

macro_rules! layouts {
    ($($name:ident $layout:ident;)+) => {$(
        mod $name {
            use super::{$layout, long, rounds, scattered, short, vanishes};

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

            #[test]
            fn short_numbers() {
                short::<$layout, _>();
            }

            #[test]
            fn long_numbers() {
                long::<$layout, _>();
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
