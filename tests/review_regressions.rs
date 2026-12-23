//! Wrong results found by differential review against exact references.
#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used, reason = "literals in this file are valid")]

use decimal::{Bid32, Context, Decimal, DecimalExp, DecimalRoots, Rounding, Scaled256, Status};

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
