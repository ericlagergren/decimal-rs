//! Wrong results found by differential review against exact references.
#![allow(clippy::unwrap_used, reason = "literals in this file are valid")]

use decimal::{
    Bid32, Bid64, Bid128, Bid256, Compact64, Context, Decimal, DotNetDecimal, Dpd64, Dpd128,
    Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Rounding, Scaled96, Scaled128, Scaled256,
    Status,
};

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

/// Zeros in the coefficient of the base used to hide a short exact power,
/// and the error of its logarithm then chose the rounding.
#[test]
fn powers_of_padded_bases() {
    use Rounding::{Ceiling, Down, Floor, HalfDown, HalfEven, HalfUp, Up};
    macro_rules! check {
        ($t:ty, $x:literal ^ $n:literal, $($mode:ident)+ => $want:literal) => {
            let x: $t = $x.parse().unwrap();
            $(let z = x.try_powi_round($n, $mode).unwrap();
            assert_eq!(z.to_string(), $want, "{x}^{} {:?}", $n, $mode);)+
        };
    }
    // Exact results do not depend on the mode.
    check!(Fixed64<9>, "3" ^ 18, Floor Ceiling HalfEven => "387420489.000000000");
    check!(Fixed128<18>, "8" ^ 9, Down Up => "134217728.000000000000000000");
    check!(Fixed256<30>, "2" ^ 10, Floor Up => "1024.000000000000000000000000000000");
    check!(Fixed256<30>, "-2" ^ 11, Down Ceiling => "-2048.000000000000000000000000000000");
    check!(DotNetDecimal, "2.0000000000000000000000000000" ^ 60, Floor Up => "1152921504606846976.0000000000");
    // Halfway results.
    check!(Fixed128<18>, "0.5" ^ 19, HalfEven HalfDown Floor => "0.000001907348632812");
    check!(Fixed128<18>, "0.5" ^ 19, HalfUp Ceiling => "0.000001907348632813");
    check!(Fixed128<18>, "1.5" ^ 19, HalfEven HalfUp => "2216.837820053100585938");
    check!(Fixed128<18>, "1.5" ^ 19, HalfDown => "2216.837820053100585937");
    check!(Bid64, "0.0500000000000000" ^ 23, HalfEven HalfDown => "1.192092895507812E-30");
    check!(Dpd64, "0.0500000000000000" ^ 23, HalfEven HalfDown => "1.192092895507812E-30");
    check!(Bid64, "0.0500000000000000" ^ 23, HalfUp => "1.192092895507813E-30");
    // Reciprocals that terminate. 125^73 has 154 digits, but 0.8^73 only 66.
    check!(Fixed96<12>, "0.5" ^ -53, Floor Up => "9007199254740992.000000000000");
    check!(Numeric<38, 10>, "0.25" ^ -43, Down Ceiling => "77371252455336267181195264.0000000000");
    check!(Bid256, "1.2500000000000000000000000000000" ^ -73, Down Up =>
        "8.42498333348457493583344221469363458551160763204392890034487820288E-8");
}

/// Equal operands of every width have equal powers.
#[test]
fn powers_ignore_the_cohort() {
    macro_rules! check {
        ($($t:ty: $long:literal),+ $(,)?) => {$(
            let short: $t = "2".parse().unwrap();
            let long: $t = $long.parse().unwrap();
            assert_eq!(short, long);
            for n in (-40..=40).filter(|&n| n != 0) {
                for mode in [Rounding::Floor, Rounding::Ceiling, Rounding::HalfEven] {
                    let (a, b) = (short.try_powi_round(n, mode), long.try_powi_round(n, mode));
                    assert_eq!(a, b, "{}^{n} {mode:?}", stringify!($t));
                }
            }
        )+};
    }
    check!(
        Bid32: "2.000000", Bid64: "2.000000000000000", Dpd64: "2.000000000000000",
        Bid128: "2.000000000000000000000000000000000",
        Dpd128: "2.000000000000000000000000000000000",
        Bid256: "2.00000000000000000000000000000000000000000000000000",
        Compact64: "2.00000000000000", Scaled96: "2.00000000000000000000000000",
        Scaled128: "2.00000000000000000000000000000000000",
        Scaled256: "2.000000000000000000000000000000000000000000000000000000000000000",
    );
    // The zeros still select the exponent of the result.
    let x: Bid64 = "2.000000000000000".parse().unwrap();
    let z = x.try_powi_round(30, Rounding::Floor).unwrap();
    assert_eq!(z.to_string(), "1073741824.000000");
}
