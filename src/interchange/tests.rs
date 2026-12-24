//! Cross the U512 and word boundaries used in the symbolic proofs.

use super::{Bid32, Rounding, Status};
use crate::bounded::{Value, Wide};

/// Tininess is tested before a carry. Exact subnormals and zeros have
/// distinct masks, as do overflow and lossless exponent clamping.
#[test]
fn flags_at_transitions() {
    let tiny = Status::SUBNORMAL;
    let rounded = Status::ROUNDED;
    let inexact = rounded | Status::INEXACT;
    let underflow = tiny | inexact | Status::UNDERFLOW;
    let clamped = Status::CLAMPED;
    for (m, e, expected) in [
        (0u64, -102, clamped),
        (0, -101, Status::EMPTY),
        (1, -101, tiny),
        (10, -102, tiny | rounded),
        (5, -102, underflow | clamped),
        (9_999_995, -102, underflow),
        (10_000_000, 0, rounded),
        (1, 91, clamped),
        (99_999_995, 89, inexact | Status::OVERFLOW),
    ] {
        let x = Value::new(true, Wide::from(m), e);
        let (z, flags) = Bid32::FORMAT.round(x, Rounding::HalfEven);
        assert_eq!(flags, expected, "{m}e{e}");
        assert!(z.neg);
    }
}

/// Use the wide product and sum as a reference for the public methods.
/// Compare the preferred quantum, zero sign and flags.
#[test]
fn fused_alignment() {
    use super::{Bid64, Bid128, Decoded};
    macro_rules! check {
        ($t:ident) => {{
            let f = $t::FORMAT;
            let max = 10u128.pow(f.p as u32) - 1;
            let leading = (max + 1) / 10;
            let lo = f.etiny();
            let hi = f.etop();
            for (m, e, n, k, z, j) in [
                // (10^p - 1)·2 - 2·10^p = -2. Rounding early gives zero.
                (max, 0, 2, 0, 2 * leading, 1),
                (max, -1, 5, 0, 1, -1),
                (max, -1, max, -1, max, 0),
                (max, 0, 1, 0, max, 0),
                (0, -2, max, 1, 0, -3),
                (1, 0, 1, 0, 1, 38),
                (1, 0, 1, 0, 1, 39),
                (max, 0, 2, 0, max, 38),
                (max, hi, 10, 0, max, hi),
                (max, hi, 1, 1, max, hi),
                (1, lo, 1, 0, 2, lo),
                (5, lo, 1, -1, 1, lo),
                (1, lo, 2, 0, 1, hi),
            ] {
                for sign in [false, true] {
                    let a = Decoded::finite(sign, m, e);
                    let b = Decoded::finite(false, n, k);
                    for neg in [false, true] {
                        let c = Decoded::finite(neg, z, j);
                        for r in [
                            Rounding::HalfEven,
                            Rounding::HalfUp,
                            Rounding::HalfDown,
                            Rounding::Floor,
                            Rounding::Ceiling,
                            Rounding::Up,
                            Rounding::Down,
                            Rounding::ZeroFiveUp,
                        ] {
                            let (got, status) =
                                $t::encode(a).mul_add_round($t::encode(b), $t::encode(c), r);
                            let (want, flags) = f.round_product(a, b, Some(c), r);
                            assert_eq!(
                                (u128::from(got.to_bits()), status),
                                (f.encode(want, false), flags),
                                "{a:?} * {b:?} + {c:?} {r:?}",
                            );
                        }
                    }
                }
            }
        }};
    }
    check!(Bid32);
    check!(Bid64);
    check!(Bid128);
}

/// Compare both the exact output word and the complete status set with
/// the arbitrary-precision context. Represent a positive tail as 0.1 of
/// one input unit, only when a guard digit will be discarded.
#[cfg(feature = "alloc")]
#[test]
fn round_with_real_cuts() -> Result<(), crate::ConversionError> {
    use super::{Bid64, Bid128, Dpd32, Dpd64, Dpd128};
    use crate::{BigUint, Decimal, bounded::ten};

    macro_rules! check {
        ($bid:ty, $dpd:ty) => {{
            let f = <$bid>::FORMAT;
            let lo = f.etiny();
            let hi = f.etop();
            let one = Wide::ONE;
            let five = Wide::from(5);
            let limit = ten(f.p);
            let cases = [
                (Wide::ZERO, lo - 1),
                (Wide::ZERO, hi + 1),
                (five, lo - 1),
                (limit - five, lo - 1),
                (limit * ten(1) - five, hi - 1),
                (limit * ten(1) - five, hi),
                (limit, lo - 2),
                (ten(f.p - 1) - one, hi + 1),
                (ten(f.p - 1), hi + 1),
                (one, hi + f.p as i64),
                (ten(153) * five, lo - 154),
                (ten(154), lo - 154),
                (Wide::MAX, lo - 155),
                (Wide::MAX, hi),
            ];
            for (m, e) in cases {
                for neg in [false, true] {
                    for tail in [false, true] {
                        if tail && (m.is_zero() || (e >= lo && m < limit)) {
                            continue;
                        }
                        let v = Value { neg, m, e, tail };
                        let mut coeff = BigUint::from_bytes_le(&m.to_le_bytes::<64>());
                        if tail {
                            coeff = coeff * 10u8 + 1u8;
                        }
                        let exact = Decimal::from_parts(neg, coeff, e - i64::from(tail))?;
                        for mode in [
                            Rounding::HalfEven,
                            Rounding::HalfUp,
                            Rounding::HalfDown,
                            Rounding::Down,
                            Rounding::Up,
                            Rounding::Floor,
                            Rounding::Ceiling,
                            Rounding::ZeroFiveUp,
                        ] {
                            let got = f.round(v, mode);
                            let (bid, status) = <$bid>::round_from(&exact, mode);
                            let (dpd, other) = <$dpd>::round_from(&exact, mode);
                            assert_eq!(got.1, status, "{exact} {mode:?}");
                            assert_eq!(got.1, other);
                            assert_eq!(<$bid>::result(got).0.to_bits(), bid.to_bits());
                            assert_eq!(<$dpd>::result(got).0.to_bits(), dpd.to_bits());
                        }
                    }
                }
            }
        }};
    }
    check!(Bid32, Dpd32);
    check!(Bid64, Dpd64);
    check!(Bid128, Dpd128);
    Ok(())
}

/// Use the actual wide kernel as an oracle for the shortcut decisions.
/// The guard digit and sticky bit here come from integer division.
#[test]
fn normal_shortcuts() {
    use super::{Bid64, Bid128, Decoded};

    // Compare decoded fields so encoding cannot hide a quantum difference.
    fn fields((x, s): (Decoded, Status)) -> (bool, crate::Kind, u128, i64, Status) {
        (x.neg, x.kind, x.coeff, x.exp, s)
    }

    for f in [Bid32::FORMAT, Bid64::FORMAT, Bid128::FORMAT] {
        let limit = 10u128.pow(f.p as u32);
        for neg in [false, true] {
            for mode in [
                Rounding::HalfEven,
                Rounding::HalfUp,
                Rounding::HalfDown,
                Rounding::Down,
                Rounding::Up,
                Rounding::Floor,
                Rounding::Ceiling,
                Rounding::ZeroFiveUp,
            ] {
                for e in [f.etiny() - 1, f.etiny(), 0, f.etop() - 1, f.etop()] {
                    for q in [limit / 10, limit - 5, limit - 2, limit - 1] {
                        for (rem, d) in [(0, 10), (1, 3), (1, 2), (2, 3), (49, 100), (51, 100)] {
                            let z = f.round_reduced(neg, e, q, rem, d, mode);
                            if !(f.etiny()..f.etop()).contains(&e) {
                                assert!(z.is_none());
                                continue;
                            }
                            let mut v = Value::new(neg, Wide::from(10 * q + 10 * rem / d), e - 1);
                            v.tail = 10 * rem % d != 0;
                            let expected = fields(f.round(v, mode));
                            assert_eq!(fields(z.unwrap()), expected);
                        }
                    }
                }
            }
        }
    }
}

/// Classification must precede coefficient equality and the zero shortcuts.
/// Compare encodings because numeric equality ignores signed zeros and NaN payloads.
#[test]
fn division_dispatch_specials() {
    use super::{Bid128, Dpd128};
    let invalid = Status::INVALID_OPERATION;
    for (a, b, want, flags) in [
        ("-NaN17", "sNaN29", "NaN29", invalid),
        ("-sNaN17", "sNaN29", "-NaN17", invalid),
        ("-NaN17", "NaN29", "-NaN17", Status::EMPTY),
        ("Infinity", "-NaN8", "-NaN8", Status::EMPTY),
        ("-Infinity", "Infinity", "NaN", invalid),
        ("Infinity", "-0", "-Infinity", Status::EMPTY),
        ("1", "-0", "-Infinity", Status::DIVISION_BY_ZERO),
        ("-0", "0", "NaN", invalid | Status::DIVISION_UNDEFINED),
        ("0", "-Infinity", "-0e-6176", Status::CLAMPED),
        ("-0e-6176", "1e1", "-0e-6176", Status::CLAMPED),
        ("0e6111", "-1e-1", "-0e6111", Status::CLAMPED),
        ("-0e-2", "-1e1", "0e-3", Status::EMPTY),
    ] {
        let check = |(z, s): (Bid128, Status)| {
            assert_eq!(
                (z.to_bits(), s),
                (want.parse::<Bid128>().unwrap().to_bits(), flags),
                "{a}/{b}"
            );
        };
        let r = Rounding::Floor;
        check(
            a.parse::<Bid128>()
                .unwrap()
                .div_round(b.parse::<Bid128>().unwrap(), r),
        );
        let (v, s) = a
            .parse::<Dpd128>()
            .unwrap()
            .div_round(b.parse::<Dpd128>().unwrap(), r);
        check((Bid128::from_bits(v.to_bid_bits()), s));
    }
}

/// Exercise the scaled, full-width and exceptional branches during CTFE.
#[test]
fn const_division128() {
    use super::{Bid128, Dpd128};

    macro_rules! check {
        ($t:ident) => {{
            const THREE: $t = $t::ONE.const_add($t::ONE).const_add($t::ONE);
            const SHORT: ($t, Status) = $t::ONE.const_div_round(THREE, Rounding::Up);
            const FULL: ($t, Status) = $t::MAX.const_div_round(
                $t::MAX.const_sub($t::MAX.const_div(THREE)),
                Rounding::HalfEven,
            );
            const INVALID: ($t, Status) = $t::ZERO.const_div_round($t::ZERO, Rounding::Floor);
            let expected = "0.3333333333333333333333333333333334"
                .parse::<$t>()
                .unwrap();
            assert_eq!(SHORT.0.to_bits(), expected.to_bits());
            assert_eq!(SHORT.1, Status::INEXACT | Status::ROUNDED);
            assert_eq!(FULL.0.to_bits(), "1.5".parse::<$t>().unwrap().to_bits());
            assert_eq!(FULL.1, Status::EMPTY);
            assert!(INVALID.0.is_nan());
            assert_eq!(
                INVALID.1,
                Status::INVALID_OPERATION | Status::DIVISION_UNDEFINED
            );
        }};
    }
    check!(Bid128);
    check!(Dpd128);
}

/// Compare signs, preferred exponents and all status bits at both
/// decimal shifts, at exact quotients and near the exponent limits.
#[test]
fn divide128_rounding() {
    use super::{Bid128, Decoded, Dpd128};

    let f = Bid128::FORMAT;
    let low = 10u128.pow(33);
    let max = low * 10 - 1;
    for (x, y) in [
        (max, max),
        (low, max),
        (max, low),
        (low + 1, low),
        (max, max - 1),
        (max - 1, max),
        (low, 2 * low),
        (3 * low, 2 * low),
        (low - 1, low),
        (1, max),
        (max, 1),
        (max, 9999),
        (max, 10000),
        (2 * low + 1, 2),
        (2 * low + 1, 20000),
        (2 * low + 3, 20000),
        (low, low - 1),
        (low, 3 * low),
        (2 * low + 1, 4 * low),
    ] {
        for (e, k) in [
            (0, 0),
            (13, -4),
            (f.etiny(), 0),
            (f.etiny() + 33, 0),
            (f.etiny(), 1),
            (f.etop(), -33),
            (f.etop(), -34),
        ] {
            for sign in [false, true] {
                let a = Decoded::finite(false, x, e);
                let b = Decoded::finite(sign, y, k);
                for r in [
                    Rounding::HalfEven,
                    Rounding::HalfUp,
                    Rounding::HalfDown,
                    Rounding::Floor,
                    Rounding::Ceiling,
                    Rounding::Down,
                    Rounding::Up,
                    Rounding::ZeroFiveUp,
                ] {
                    let (z, flags) = f.round_quotient(a, b, r);
                    let want = (Bid128::encode(z).to_bits(), flags);
                    for narrow in [false, true] {
                        let (v, s) =
                            f.division_dispatch(a, b, r, narrow, &crate::bounded::compact::POW10);
                        assert_eq!(
                            (Bid128::encode(v).to_bits(), s),
                            want,
                            "{a:?}/{b:?} {r:?} {narrow}"
                        );
                    }
                    let (v, s) = Bid128::encode(a).const_div_round(Bid128::encode(b), r);
                    assert_eq!((v.to_bits(), s), want, "{a:?} / {b:?} {r:?}");
                    let (v, s) = Dpd128::encode(a).const_div_round(Dpd128::encode(b), r);
                    assert_eq!((v.to_bid_bits(), s), want);
                    let (v, s) = Bid128::encode(a).div_round(Bid128::encode(b), r);
                    assert_eq!((v.to_bits(), s), want, "{a:?} / {b:?} {r:?}");
                    let (v, s) = Dpd128::encode(a).div_round(Dpd128::encode(b), r);
                    assert_eq!((v.to_bid_bits(), s), want);
                }
            }
        }
    }
}

/// Exercise each possible number of removable zeros at both shifts.
/// The exact shortcut includes Emin and Etop and defers beyond them.
#[test]
fn exact_division_preferred_exponent() {
    use super::{Bid128, Decoded, Dpd128};

    let f = Bid128::FORMAT;
    let low = 10u128.pow(33);
    let emin = 1 - f.emax;
    for zeros in 0..=33 {
        let factor = 10u128.pow(zeros);
        let above = low + factor;
        let below = if zeros == 33 { low } else { above };
        for (x, y, coeff, shift) in [
            (above, low, above / factor, 33),
            (below, 2 * low, 5 * below / factor, 34),
        ] {
            let places = shift - i64::from(zeros);
            for e in [emin - 1, emin, 0, f.etop(), f.etop() + 1] {
                let a = Decoded::finite(true, x, e.min(f.etop()));
                let b = Decoded::finite(false, y, a.exp - e - places);
                let mode = Rounding::HalfEven;
                let direct = f.divide128(a, b, mode, false, &crate::bounded::compact::POW10);
                assert_eq!(direct.is_some(), (emin..=f.etop()).contains(&e));
                if let Some((v, flags)) = direct {
                    assert_eq!(
                        (v.neg, v.coeff, v.exp, flags),
                        (true, coeff, e, Status::EMPTY)
                    );
                }
                let (w, flags) = f.round_quotient(a, b, mode);
                let bid = Bid128::encode(a).div_round(Bid128::encode(b), mode);
                let dpd = Dpd128::encode(a).div_round(Dpd128::encode(b), mode);
                assert_eq!(
                    (bid.0.to_bits(), bid.1),
                    (Bid128::encode(w).to_bits(), flags)
                );
                assert_eq!(
                    (dpd.0.to_bits(), dpd.1),
                    (Dpd128::encode(w).to_bits(), flags)
                );
            }
        }
        // Existing trailing zeros at the preferred exponent must survive.
        let a = Decoded::finite(false, factor, -3);
        let b = Decoded::finite(true, 1, 2);
        let got = f.divide128(a, b, Rounding::Up, false, &crate::bounded::compact::POW10);
        assert_eq!(
            got.map(|(v, s)| (v.neg, v.coeff, v.exp, s)),
            Some((true, factor, -5, Status::EMPTY))
        );
    }
}

/// The coefficient and exponent of exact roots must retain their
/// preferred quantum. Inexact roots must match every wide rounding flag.
#[test]
fn decimal128_root_and_status() {
    use super::{Bid128, Decoded, Dpd128};

    let f = Bid128::FORMAT;
    let max = Bid128::MAX_COEFFICIENT;
    for e in [
        f.etiny(),
        f.etiny() + 1,
        -3,
        -2,
        0,
        1,
        f.etop() - 1,
        f.etop(),
    ] {
        for m in [
            1,
            2,
            3,
            4,
            10,
            25,
            101,
            144,
            999,
            10u128.pow(33) - 1,
            max - 1,
            max,
        ] {
            let x = Decoded::finite(false, m, e);
            let wide = x.wide().sqrt(34);
            let bid = Bid128::encode(x);
            let dpd = Dpd128::encode(x);
            for mode in [
                Rounding::HalfEven,
                Rounding::HalfUp,
                Rounding::HalfDown,
                Rounding::Up,
                Rounding::Down,
                Rounding::Floor,
                Rounding::Ceiling,
                Rounding::ZeroFiveUp,
            ] {
                let (expected, flags) = f.round(wide, mode);
                let want = (Bid128::encode(expected).to_bits(), flags);
                let (y, status) = bid.sqrt_round(mode);
                assert_eq!((y.to_bits(), status), want, "{m}e{e} {mode:?}");
                let (z, status) = dpd.sqrt_round(mode);
                assert_eq!((z.to_bid_bits(), status), want, "{m}e{e} {mode:?}");
            }
        }
    }
}

/// Exercise both sides of the 34-place alignment limit, the 69th
/// digit, cancellation down to zero or one unit, and exponent limits.
#[test]
fn wide_fused128_matches_single_rounding() {
    use super::{Bid128, Decoded, Dpd128};

    let f = Bid128::FORMAT;
    let limit = 10u128.pow(34);
    let leading = limit / 10;
    let max = limit - 1;
    for (x, y, z, gap) in [
        (max, max, max, 0),
        (max, max, max, 33),
        (max, max, max, 34),
        (max, max, 1, 34),
        (max, max, 2, 34),
        (max, max, max - 1, 34),
        (leading, max, max, 33),
        (leading, leading, leading, 33),
        (max, leading, leading, 0),
        (max, leading, leading / 2 - 1, 0),
        (max, leading, leading / 2, 0),
        (max, leading, leading / 2 + 1, 0),
        (max, max, max, -1),
        (leading, leading + 1, 1, -35),
        (leading * 5, leading + 1, 1, -34),
        (leading * 5, leading + 1, 10, -1),
        (max, max, max, 35),
        (max, max, leading, 35),
        (max, max, leading * 5, 35),
        (max, max, 1, 35),
        (leading * 5 - 1, leading, max - 1, 67),
        (leading * 5, leading, max - 1, 67),
        (leading * 5 + 1, leading, max - 1, 67),
        (max, max, max, 68),
        (max, max, max, 69),
        (max, max, max, 6000),
    ] {
        for e in [f.etiny() - 33, f.etiny(), -66, 0, f.etop() - 34] {
            if !(f.etiny()..=f.etop()).contains(&(e + gap)) {
                continue;
            }
            for neg in [false, true] {
                let a = Decoded::finite(neg, x, e / 2);
                let b = Decoded::finite(false, y, e - e / 2);
                for sign in [false, true] {
                    let c = Decoded::finite(sign, z, e + gap);
                    for mode in [
                        Rounding::HalfEven,
                        Rounding::HalfUp,
                        Rounding::HalfDown,
                        Rounding::Floor,
                        Rounding::Ceiling,
                        Rounding::Up,
                        Rounding::Down,
                        Rounding::ZeroFiveUp,
                    ] {
                        let (expected, flags) = f.round_product(a, b, Some(c), mode);
                        let want = (Bid128::encode(expected).to_bits(), flags);
                        let (v, s) = Bid128::encode(a).mul_add_round(
                            Bid128::encode(b),
                            Bid128::encode(c),
                            mode,
                        );
                        assert_eq!((v.to_bits(), s), want, "{a:?} * {b:?} + {c:?} {mode:?}");
                        let (v, s) = Dpd128::encode(a).mul_add_round(
                            Dpd128::encode(b),
                            Dpd128::encode(c),
                            mode,
                        );
                        assert_eq!((v.to_bid_bits(), s), want);
                    }
                }
            }
        }
    }
}
