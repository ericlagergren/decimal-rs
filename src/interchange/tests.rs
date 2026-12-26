//! Cross the U512 and word boundaries used in the symbolic proofs.

use ruint::Uint;

use super::{
    Bid32, Decoded, Rounding, Status,
    divide::quotient,
    kernel::{K32, K128, Layout},
    reference::{Answer, Exact, MODES, Number, Word},
};
use crate::bounded::{Value, Wide, compact::POW10};

/// Exponent range of decimal128.
const LOW: i64 = <K128 as Layout<2>>::LOW;
const HIGH: i64 = <K128 as Layout<2>>::HIGH;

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
        let (z, flags) = Decoded::round_value::<K32, _>(&x, Rounding::HalfEven);
        assert_eq!(flags, expected, "{m}e{e}");
        assert!(z.neg);
    }
}

/// Compare the public methods with the reference.
/// This includes the preferred quantum, zero sign and flags.
#[test]
fn fused_alignment() {
    use super::{Bid64, Bid128};
    macro_rules! check {
        ($t:ident) => {{
            let f = $t::model();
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
                        for r in MODES {
                            let (got, status) =
                                $t::encode(a).mul_add_round($t::encode(b), $t::encode(c), r);
                            let want =
                                f.fused(Number::from(a), Number::from(b), Number::from(c), r);
                            assert_eq!(
                                (got.raw(), status),
                                f.expect::<$t>(want),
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
    use super::{Bid64, Bid128, Dpd32, Dpd64, Dpd128, kernel::K64};
    use crate::{BigUint, Decimal, bounded::ten};

    macro_rules! check {
        ($layout:ty, $bid:ty, $dpd:ty) => {{
            let p = <$bid>::DIGITS;
            let lo = <$bid>::ETINY;
            let hi = <$bid>::ETOP;
            let one = Wide::ONE;
            let five = Wide::from(5);
            let limit = ten(p);
            let cases = [
                (Wide::ZERO, lo - 1),
                (Wide::ZERO, hi + 1),
                (five, lo - 1),
                (limit - five, lo - 1),
                (limit * ten(1) - five, hi - 1),
                (limit * ten(1) - five, hi),
                (limit, lo - 2),
                (ten(p - 1) - one, hi + 1),
                (ten(p - 1), hi + 1),
                (one, hi + p as i64),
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
                        for mode in MODES {
                            let got = Decoded::round_value::<$layout, _>(&v, mode);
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
    check!(K32, Bid32, Dpd32);
    check!(K64, Bid64, Dpd64);
    check!(K128, Bid128, Dpd128);
    Ok(())
}

/// Compare the shortcut decisions with the reference. The guard digit and
/// the sticky tail here come from integer division.
#[test]
fn normal_shortcuts() {
    use super::{fast::round_reduced, reference::Model};

    // Compare decoded fields so encoding cannot hide a quantum difference.
    fn fields((x, flags): (Decoded, Status)) -> Answer {
        (Number::from(x), flags)
    }

    let model = Model::<512, 8>::new(128);
    let limit = 10u128.pow(34);
    for neg in [false, true] {
        for mode in MODES {
            for e in [LOW - 1, LOW, 0, HIGH - 1, HIGH] {
                for q in [limit / 10, limit - 5, limit - 2, limit - 1] {
                    for (rem, d) in [(0, 10), (1, 3), (1, 2), (2, 3), (49, 100), (51, 100)] {
                        let z = round_reduced(neg, e, q, rem, d, mode);
                        if !(LOW..HIGH).contains(&e) {
                            assert!(z.is_none());
                            continue;
                        }
                        let v = Exact {
                            neg,
                            coeff: Uint::from(10 * q + 10 * rem / d),
                            exp: e - 1,
                            tail: 10 * rem % d != 0,
                        };
                        let expected = model.finish(v, v.exp, mode);
                        assert_eq!(fields(z.unwrap()), expected);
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
    use super::{Bid128, Dpd128};

    let m = Bid128::model();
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
            (LOW, 0),
            (LOW + 33, 0),
            (LOW, 1),
            (HIGH, -33),
            (HIGH, -34),
        ] {
            for sign in [false, true] {
                let a = Decoded::finite(false, x, e);
                let b = Decoded::finite(sign, y, k);
                for r in MODES {
                    let want = m.divide(Number::from(a), Number::from(b), r);
                    let bid = m.expect::<Bid128>(want);
                    let dpd = m.expect::<Dpd128>(want);
                    for narrow in [false, true] {
                        let z = quotient(a, b, r, narrow, &POW10);
                        if let Some((v, s)) = z {
                            assert_eq!((Number::from(v), s), want, "{a:?}/{b:?} {r:?} {narrow}");
                        } else {
                            // Only results next to the exponent limits defer.
                            let inner = matches!(want.0, Number::Finite { exp, .. } if (Bid128::EMIN..HIGH).contains(&exp));
                            assert!(!inner, "{a:?}/{b:?} {r:?} {narrow}");
                        }
                    }
                    let (v, s) = Bid128::encode(a).const_div_round(Bid128::encode(b), r);
                    assert_eq!((v.raw(), s), bid, "{a:?} / {b:?} {r:?}");
                    let (v, s) = Dpd128::encode(a).const_div_round(Dpd128::encode(b), r);
                    assert_eq!((v.raw(), s), dpd, "{a:?} / {b:?} {r:?}");
                    let (v, s) = Bid128::encode(a).div_round(Bid128::encode(b), r);
                    assert_eq!((v.raw(), s), bid, "{a:?} / {b:?} {r:?}");
                    let (v, s) = Dpd128::encode(a).div_round(Dpd128::encode(b), r);
                    assert_eq!((v.raw(), s), dpd, "{a:?} / {b:?} {r:?}");
                }
            }
        }
    }
}

/// Exercise each possible number of removable zeros at both shifts.
/// The exact shortcut includes Emin and Etop and defers beyond them.
#[test]
fn exact_division_preferred_exponent() {
    use super::{Bid128, Dpd128};

    let m = Bid128::model();
    let low = 10u128.pow(33);
    let emin = Bid128::EMIN;
    for zeros in 0..=33 {
        let factor = 10u128.pow(zeros);
        let above = low + factor;
        let below = if zeros == 33 { low } else { above };
        for (x, y, coeff, shift) in [
            (above, low, above / factor, 33),
            (below, 2 * low, 5 * below / factor, 34),
        ] {
            let places = shift - i64::from(zeros);
            for e in [emin - 1, emin, 0, HIGH, HIGH + 1] {
                let a = Decoded::finite(true, x, e.min(HIGH));
                let b = Decoded::finite(false, y, a.exp - e - places);
                let mode = Rounding::HalfEven;
                let direct = quotient(a, b, mode, false, &POW10);
                assert_eq!(direct.is_some(), (emin..=HIGH).contains(&e));
                if let Some((v, flags)) = direct {
                    assert_eq!(
                        (v.neg, v.coeff, v.exp, flags),
                        (true, coeff, e, Status::EMPTY)
                    );
                }
                let want = m.divide(Number::from(a), Number::from(b), mode);
                let (v, flags) = Bid128::encode(a).div_round(Bid128::encode(b), mode);
                assert_eq!((v.raw(), flags), m.expect::<Bid128>(want));
                let (v, flags) = Dpd128::encode(a).div_round(Dpd128::encode(b), mode);
                assert_eq!((v.raw(), flags), m.expect::<Dpd128>(want));
            }
        }
        // Existing trailing zeros at the preferred exponent must survive.
        let a = Decoded::finite(false, factor, -3);
        let b = Decoded::finite(true, 1, 2);
        let got = quotient(a, b, Rounding::Up, false, &POW10);
        assert_eq!(
            got.map(|(v, s)| (v.neg, v.coeff, v.exp, s)),
            Some((true, factor, -5, Status::EMPTY))
        );
    }
}

/// The coefficient and exponent of exact roots must retain their
/// preferred quantum. Inexact roots must match every rounding flag.
#[test]
fn decimal128_root_and_status() {
    use super::{Bid128, Dpd128};

    let f = Bid128::model();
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
            let bid = Bid128::encode(x);
            let dpd = Dpd128::encode(x);
            for mode in MODES {
                let want = f.sqrt(Number::from(x), mode);
                let (y, status) = bid.sqrt_round(mode);
                assert_eq!(
                    (y.raw(), status),
                    f.expect::<Bid128>(want),
                    "{m}e{e} {mode:?}"
                );
                let (z, status) = dpd.sqrt_round(mode);
                assert_eq!(
                    (z.raw(), status),
                    f.expect::<Dpd128>(want),
                    "{m}e{e} {mode:?}"
                );
            }
        }
    }
}

/// Exercise both sides of the 34-place alignment limit, the 69th
/// digit, cancellation down to zero or one unit, and exponent limits.
#[test]
fn wide_fused128_matches_single_rounding() {
    use super::{Bid128, Dpd128};

    let f = Bid128::model();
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
                    for mode in MODES {
                        let want = f.fused(Number::from(a), Number::from(b), Number::from(c), mode);
                        let (v, s) = Bid128::encode(a).mul_add_round(
                            Bid128::encode(b),
                            Bid128::encode(c),
                            mode,
                        );
                        assert_eq!(
                            (v.raw(), s),
                            f.expect::<Bid128>(want),
                            "{a:?} * {b:?} + {c:?} {mode:?}"
                        );
                        let (v, s) = Dpd128::encode(a).mul_add_round(
                            Dpd128::encode(b),
                            Dpd128::encode(c),
                            mode,
                        );
                        assert_eq!(
                            (v.raw(), s),
                            f.expect::<Dpd128>(want),
                            "{a:?} * {b:?} + {c:?} {mode:?}"
                        );
                    }
                }
            }
        }
    }
}
