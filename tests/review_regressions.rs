//! Wrong results found by differential review against exact references.
#![allow(clippy::unwrap_used, reason = "literals in this file are valid")]

use decimal::{Bid32, Context, Decimal, Rounding, Scaled256, Status};

/// Parse a literal in a test.
fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

/// Fractional digits alone do not make an operand negligible.
#[test]
fn hypot_long_fraction() {
    let five = Decimal::from(5);
    assert_eq!(d("4").try_hypot(&d("3.000000000000000000")), Ok(five));
    let mut cx = Context::new(7).unwrap();
    assert_eq!(cx.hypot(&d("4E3"), &d("29.51552649")), d("4000.109"));
}

/// The working scale has to cover the leading zeros of the ratio.
#[test]
fn atan2_small_ratio() {
    let mut cx = Context::DEFAULT;
    assert_eq!(cx.atan2(&d("1"), &d("3E40")), d("3.333333333333333E-41"));
    assert_eq!(cx.atan2(&d("2"), &d("3E47")), d("6.666666666666667E-48"));
}

/// 1/x is still visible in 77 digits beyond 10^41.
#[test]
fn ln_1p_wide() {
    let x: Scaled256 = "1e42".parse().unwrap();
    let mut cx = Context::new(76).unwrap();
    let want = cx.ln_1p(&d("1e42"));
    let got = Decimal::from(x.try_ln_1p().unwrap());
    assert_eq!(cx.round(&got), want);
}

/// Directed rounding just inside -1 never needs more digits.
#[test]
fn exp_m1_directed() {
    for x in ["-296", "-800", "-999"] {
        let (z, f) = x.parse::<Bid32>().unwrap().exp_m1_round(Rounding::Down);
        assert_eq!(z, "-0.9999999".parse().unwrap());
        assert!(!f.contains(Status::INSUFFICIENT_STORAGE));
    }
}

/// Evaluate atan(y/x) in two directions and to nearest.
fn wide_angles(y: &str, x: &str) -> [String; 3] {
    let (y, x): (Scaled256, Scaled256) = (y.parse().unwrap(), x.parse().unwrap());
    [Rounding::Down, Rounding::HalfEven, Rounding::Up]
        .map(|mode| Decimal::from(y.try_atan2_round(&x, mode).unwrap()).to_string())
}

/// The quotient lies 10^-153 above a 77-digit number, relatively. The cubic
/// term is larger for a ratio near 10^-46 but not near 10^-124.
#[test]
fn atan2_wide_quotient_near_boundary() {
    let threes = "3".repeat(74);
    let y = format!("1{threes}37");
    let x = "10000000000000000000000000000000000000000000000000000000000000000000000000003E-76";
    let at = |last: u8, e: i32| format!("1.{threes}3{last}E-{e}");
    let y = |e: i32| format!("{y}E-{e}");
    assert_eq!(wide_angles(&y(122), x), [at(2, 46), at(3, 46), at(3, 46)]);
    assert_eq!(
        wide_angles(&y(200), x),
        [at(3, 124), at(3, 124), at(4, 124)]
    );
}

/// The same distance above a midpoint of two 77-digit numbers.
#[test]
fn atan2_wide_quotient_near_midpoint() {
    let y = "1166666666666666666666666666666666666666666666666666666666666666666666666667E-125";
    let x = "10000000000000000000000000000000000000000000000000000000000000000000000000003E-76";
    let below =
        "1.1666666666666666666666666666666666666666666666666666666666666666666666666666E-50";
    let above =
        "1.1666666666666666666666666666666666666666666666666666666666666666666666666667E-50";
    assert_eq!(wide_angles(y, x), [below, below, above]);
}

/// Long operands bring the quotient arbitrarily close to a short boundary.
#[test]
fn atan2_long_operands() {
    let x = format!("1{}3", "0".repeat(99));
    // y = 1333333333333333 x + 1
    let y = format!("1333333333333333{}4000000000000000", "0".repeat(84));
    for (e, want) in [
        (55, ["1.333333333333332E-40", "1.333333333333333E-40"]),
        (70, ["1.333333333333332E-55", "1.333333333333333E-55"]),
        (200, ["1.333333333333333E-185", "1.333333333333334E-185"]),
    ] {
        let y = d(&format!("{y}E-{e}"));
        for (mode, want) in [Rounding::Down, Rounding::Up].into_iter().zip(want) {
            let mut cx = Context::DEFAULT.with_rounding(mode);
            assert_eq!(cx.atan2(&y, &d(&x)), d(want), "{mode:?} {e}");
        }
    }
}

/// A second evaluation covers the digits of the base as well.
#[test]
fn log_long_base() {
    let base = |n: u8| d(&format!("{n}.{}1", "0".repeat(300)));
    let mut cx = Context::new(16).unwrap().with_rounding(Rounding::Down);
    assert_eq!(cx.log_base(&d("100"), &base(10)), d("1.999999999999999"));
    // Just below the tie between one and two.
    let mut cx = Context::new(1).unwrap();
    assert_eq!(cx.log_base(&d("8"), &base(4)), Decimal::ONE);
}
