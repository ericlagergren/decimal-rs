//! Wrong results found by differential review against exact references.
#![allow(clippy::unwrap_used, reason = "literals in this file are valid")]

use numkit::{
    Bid32, Bid64, Bid128, Bid256, Compact64, Context, Decimal, DotNetDecimal, Dpd64, Dpd128,
    Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Rounding, Scaled96, Scaled128,
    Scaled256, Status,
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
            // The powers of two outgrow the short types, and the coefficients
            // with zeros outgrow the 153 digits of an exact power.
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

/// A fractional power is rational only if its base is a perfect power. The
/// error of the logarithm used to choose the rounding of these results.
#[test]
fn fractional_powers_that_end() {
    use Rounding::{Ceiling, Down, Floor, HalfDown, HalfEven, HalfUp, Up};
    macro_rules! check {
        ($t:ty, $x:literal ^ $y:literal, $($mode:ident)+ => $want:literal) => {
            let (x, y): ($t, $t) = ($x.parse().unwrap(), $y.parse().unwrap());
            $(let z = x.try_pow_round(&y, $mode).unwrap();
            assert_eq!(z.to_string(), $want, "{x}^{y} {:?}", $mode);)+
        };
    }
    check!(Fixed64<9>, "4" ^ "1.5", Floor Ceiling HalfEven => "8.000000000");
    check!(Fixed64<9>, "4" ^ "-1.5", Down Up => "0.125000000");
    check!(Fixed128<18>, "32" ^ "0.2", Floor Up => "2.000000000000000000");
    check!(Fixed128<18>, "0.00032" ^ "-1.2", Floor Up => "15625.000000000000000000");
    check!(Fixed256<30>, "1000000" ^ "2.5", Down Up => "1000000000000000.000000000000000000000000000000");
    check!(Numeric<38, 10>, "1.4641" ^ "0.75", Floor Ceiling => "1.3310000000");
    check!(Bid64, "1E-300" ^ "0.35", Down Up => "1.000000000000000E-105");
    check!(Dpd128, "65536" ^ "0.0625", Down Up => "2.000000000000000000000000000000000");
    // Halfway: 0.125, 3.375 and 1 / 8.
    check!(Fixed32<2>, "0.25" ^ "1.5", HalfEven HalfDown => "0.12");
    check!(Fixed32<2>, "0.25" ^ "1.5", HalfUp => "0.13");
    check!(Fixed32<2>, "2.25" ^ "1.5", HalfEven HalfUp => "3.38");
    check!(Fixed32<2>, "4" ^ "-1.5", HalfEven HalfDown => "0.12");
    // Not a perfect power, although 27^(2/3) is one of its neighbors.
    check!(Fixed64<9>, "27" ^ "0.666666667", HalfEven => "9.000000010");
}

/// The logarithm times the exponent can vanish in the workspace.
#[test]
fn powers_beside_one() {
    use Rounding::{Ceiling, Floor, HalfEven};
    let half: Bid64 = "0.5".parse().unwrap();
    let tiny = Bid64::MIN_POSITIVE_SUBNORMAL;
    for (y, low, high) in [
        (tiny, "0.9999999999999999", "1.000000000000000"),
        (-tiny, "1.000000000000000", "1.000000000000001"),
    ] {
        let power = |mode| half.pow_round(y, mode);
        let inexact = Status::INEXACT | Status::ROUNDED;
        assert_eq!(power(Floor).0.to_string(), low);
        assert_eq!(power(Ceiling).0.to_string(), high);
        assert_eq!(power(HalfEven).0.to_string(), "1.000000000000000");
        assert_eq!(power(Floor).1, inexact);
    }
}

/// A power of ten beyond every context has no digits to round, but it still
/// overflows or underflows. The conditions used to be lost.
#[test]
fn powers_of_ten_out_of_range() {
    let lost = Status::INEXACT | Status::ROUNDED;
    for (x, y, large) in [
        ("1E-1322", "-845365271721587515.5", true),
        ("1E+1322", "845365271721587515.5", true),
        ("1E+1322", "-845365271721587515.5", false),
        ("1E-1322", "845365271721587515.5", false),
    ] {
        let mut cx = Context::DEFAULT.with_rounding(Rounding::Down);
        let z = cx.pow(&d(x), &d(y));
        if large {
            assert_eq!(z, d("9.999999999999999E+999999999999999999"), "{x}^{y}");
            assert_eq!(cx.status(), lost | Status::OVERFLOW, "{x}^{y}");
        } else {
            assert!(z.is_zero(), "{x}^{y}");
            assert!(cx.status().contains(lost | Status::UNDERFLOW), "{x}^{y}");
        }
        let z = cx.with_rounding(Rounding::HalfEven).pow(&d(x), &d(y));
        assert_eq!(z.is_infinite(), large, "{x}^{y}");
    }
}

/// The first correction is positive even when it is below 10^-128.
#[test]
fn powers_of_neighbors_of_one() {
    let x: Bid256 = format!("1.{}1", "0".repeat(58)).parse().unwrap();
    let y = "1.0000000001".parse().unwrap();
    let low: Bid256 = format!("{x}0000000001").parse().unwrap();
    assert_eq!(x.pow_round(y, Rounding::Down).0, low);
    assert_eq!(x.pow_round(y, Rounding::Up).0, low.next_up());
    let tiny: Bid256 = format!("1.{}1", "0".repeat(68)).parse().unwrap();
    assert_eq!(tiny.pow_round(tiny, Rounding::Up).0, tiny.next_up());
}

/// (1+d)^(-1-d) = 1-d+d^3/2+... . The quadratic terms cancel.
#[test]
fn reciprocal_power_near_one() {
    let x: Bid256 = format!("1.{}1", "0".repeat(68)).parse().unwrap();
    let low: Bid256 = format!("0.{}", "9".repeat(69)).parse().unwrap();
    assert_eq!(x.pow_round(-x, Rounding::Down).0, low);
    assert_eq!(x.pow_round(-x, Rounding::Up).0, low.next_up());
}

/// The longest operands, with 77 digits and d = 10^-76. In (1+d)^(2-d) the
/// quadratic terms cancel too, which leaves 1 + 2d - 3d³/2.
#[test]
fn quadratic_terms_that_cancel() {
    let one = |digit: u8| -> Scaled256 { format!("1.{}{digit}", "0".repeat(75)).parse().unwrap() };
    let two: Scaled256 = format!("1.{}", "9".repeat(76)).parse().unwrap();
    assert_eq!(one(1).try_pow_round(&two, Rounding::Down), Ok(one(1)));
    assert_eq!(one(1).try_pow_round(&two, Rounding::HalfEven), Ok(one(2)));
    assert_eq!(one(1).try_pow_round(&two, Rounding::Up), Ok(one(2)));
}

/// (1 + 32t)^(-1/4 - 5t) = 1 - 8t + (35840/3)t^4 + O(t^5).
/// The first nonzero correction is positive on both sides of one.
#[test]
fn cubic_terms_that_cancel() {
    for sign in ["", "-"] {
        let t = d(&format!("{sign}1E-69"));
        let x = Bid256::try_from(&(d("1") + d("32") * &t)).unwrap();
        let y = Bid256::try_from(&(d("-0.25") - d("5") * &t)).unwrap();
        let low = Bid256::try_from(&(d("1") - d("8") * &t)).unwrap();
        assert_eq!(x.pow_round(y, Rounding::Down).0, low);
        assert_eq!(x.pow_round(y, Rounding::Up).0, low.next_up());
    }
}

/// Bases beside a short number, with a last digit too small for its square
/// to show in 128 places. Repeated multiplication is exact.
#[test]
fn powers_beside_short_numbers() {
    let modes = [
        Rounding::HalfEven,
        Rounding::Down,
        Rounding::Up,
        Rounding::ZeroFiveUp,
    ];
    for short in ["1", "2", "3", "7", "1.5", "100", "0.03"] {
        // The series starts at a distance of 10^-16. The last digit then moves
        // to the end of the coefficient.
        for places in [15, 16, 17, 18, 19, 25, 40, 55, 63, 66, 67] {
            for sign in ["", "-"] {
                let x = d(short) + d(&format!("{sign}1E-{places}"));
                let y = Bid256::try_from(&x).unwrap();
                let mut exact = x.clone();
                for n in 2..=8 {
                    exact *= &x;
                    for mode in modes {
                        let mut cx = Context::DECIMAL256.with_rounding(mode);
                        let z = y.try_powi_round(n, mode).unwrap();
                        assert_eq!(Decimal::from(z), cx.round(&exact), "{x}^{n} {mode:?}");
                    }
                }
            }
        }
    }
}

/// The power of the short number repeats, but the first two terms of the
/// result end. For 0.6 (1 + d) with d = 10^-69 / 3, the inverse cube is
/// (1 - 3d) / 0.216, which has 70 digits, and 6d² / 0.216 more.
#[test]
fn powers_beside_repeating_reciprocals() {
    let zeros = |n: usize| "0".repeat(n);
    let cases = [
        (format!("0.6{}2", zeros(68)), "-3"),
        (format!("3.{}1", zeros(68)), "-3"),
        (format!("5.{}7", zeros(68)), "-3"),
        (format!("9.{}18", zeros(67)), "-0.5"),
        (format!("36.{}72", zeros(66)), "-1.5"),
    ];
    for (x, y) in cases {
        let (a, b): (Bid256, Bid256) = (x.parse().unwrap(), y.parse().unwrap());
        for mode in [
            Rounding::Down,
            Rounding::Up,
            Rounding::HalfEven,
            Rounding::HalfDown,
            Rounding::HalfCeiling,
            Rounding::HalfFloor,
            Rounding::ZeroFiveUp,
        ] {
            let want = Context::DECIMAL256.with_rounding(mode).pow(&d(&x), &d(y));
            let z = Decimal::from(a.pow_round(b, mode).0);
            assert_eq!(z, want, "{x}^{y} {mode:?}");
        }
    }
    let power = |x: &str, y: &str, mode| {
        let (x, y): (Bid256, Bid256) = (x.parse().unwrap(), y.parse().unwrap());
        Decimal::from(x.pow_round(y, mode).0)
    };
    let z = power(&format!("0.6{}2", zeros(68)), "-3", Rounding::Down);
    assert_eq!(z, d(&format!("4.{}625", "629".repeat(22))));

    // The longest operands, where the third term is only 32 units of 10^-152.
    let x: Scaled256 = format!("0.5625{}45", "0".repeat(71)).parse().unwrap();
    let y: Scaled256 = "-0.5".parse().unwrap();
    for (mode, last) in [(Rounding::Down, 8), (Rounding::Up, 9)] {
        let z = Decimal::from(x.try_pow_round(&y, mode).unwrap());
        assert_eq!(z, d(&format!("1.{}2{last}", "3".repeat(74))));
    }
}

/// Exponents that are not integers, or too long for an exact power. The
/// context evaluates them again with more digits until the rounding is clear.
#[test]
fn powers_with_long_exponents() {
    let last = |s: &str, zeros: usize, digit: u8| format!("{s}{}{digit}", "0".repeat(zeros));
    let cases = [
        // The exponent is almost one or two, which cancels the third term.
        (last("1.", 64, 1), last("1.", 64, 7)),
        (format!("0.{}", "9".repeat(67)), last("2.", 65, 5)),
        // (1 + d)^(2 - d) leaves about d³, and (1 + d)^(0.5 + d/8) less.
        (last("1.", 65, 1), format!("1.{}", "9".repeat(66))),
        (last("1.", 63, 8), last("0.5", 63, 1)),
        // An integer above 2^32, and a denominator above it.
        (last("1.", 67, 3), "530000000000".into()),
        (last("1.", 58, 1), "0.000000000005".into()),
        // The power of the short number is exact, but not one.
        (last("4.", 67, 3), "1.5".into()),
        (last("32.", 66, 3), "-1.2".into()),
        (last("1", 68, 1), "2.5".into()),
        // Distances where the series begins, and its largest terms.
        (last("1.", 17, 2), "0.4".into()),
        (last("25.", 20, 3), "-0.5".into()),
        (format!("0.{}6", "9".repeat(18)), "1.5".into()),
        (last("1.", 16, 9), "9.7".into()),
        (last("1.", 40, 1), last("7", 21, 3)),
    ];
    for (x, y) in cases {
        let (a, b): (Bid256, Bid256) = (x.parse().unwrap(), y.parse().unwrap());
        for mode in [Rounding::Floor, Rounding::HalfEven, Rounding::Ceiling] {
            let mut cx = Context::DECIMAL256.with_rounding(mode);
            let want = cx.pow(&d(&x), &d(&y));
            assert_eq!(
                Decimal::from(a.pow_round(b, mode).0),
                want,
                "{x}^{y} {mode:?}"
            );
        }
    }
    // Known digits for one of each, in case both evaluations agree on an error.
    let power = |x: &str, y: &str, mode| {
        let (x, y): (Bid256, Bid256) = (x.parse().unwrap(), y.parse().unwrap());
        Decimal::from(x.pow_round(y, mode).0)
    };
    let x = format!("0.{}", "9".repeat(67));
    let z = power(&x, &last("2.", 65, 5), Rounding::Down);
    assert_eq!(z, d(&format!("0.{}7999", "9".repeat(66))));
    // 8 + 3E-68 and 1.9E-137, which rounding up has to notice.
    let z = power(&last("4.", 67, 1), "1.5", Rounding::Up);
    assert_eq!(z, d(&format!("8.{}31", "0".repeat(67))));
}

/// The third term of (1 - 10^-70)^y decides these, near 10^-140.
#[test]
fn powers_beside_ten() {
    let nines: Bid256 = "9".repeat(70).parse().unwrap();
    for (y, mode, last, e) in [
        ("3", Rounding::Down, "7", 209),
        ("3", Rounding::Up, "8", 209),
        ("2.5", Rounding::HalfEven, "8", 174),
        ("0.5", Rounding::HalfEven, "9", 34),
    ] {
        let z = nines.try_pow_round(&y.parse().unwrap(), mode).unwrap();
        let want = format!("9.{}{last}E+{e}", "9".repeat(68));
        assert_eq!(z, want.parse().unwrap(), "{y}");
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

/// The seed of the logarithm and the arctangent has fewer correct bits than
/// the iteration assumed. At some precisions the last digits were wrong.
#[test]
fn seed_of_long_inverses() {
    type Function = fn(&mut Context, &Decimal) -> Decimal;
    let functions: [(Function, &str); 3] = [
        (|c, x| c.ln(x), "6.4"),
        (|c, x| c.log10(x), "6.4"),
        (|c, x| c.atan(x), "0.37"),
    ];
    for (f, x) in functions {
        let mut cx = Context::new(6350).unwrap();
        let wide = f(&mut Context::new(6390).unwrap(), &d(x));
        assert_eq!(f(&mut cx, &d(x)), cx.round(&wide), "{x}");
    }
}

/// The second evaluation of these powers has about 6350 places.
#[test]
fn exact_powers_of_small_bases() {
    for (p, mode, x, y, want) in [
        (16, Rounding::Down, "1.21E-2070", "1.5", "1.331E-3105"),
        (7, Rounding::Ceiling, "6.4E-2059", "-0.5", "1.25E+1029"),
        (70, Rounding::Ceiling, "1.6E-599", "-2.5", "9.765625E+1496"),
        (16, Rounding::Down, "1.024E-2067", "1.2", "4.096E-2481"),
    ] {
        let mut cx = Context::new(p).unwrap().with_rounding(mode);
        assert_eq!(cx.pow(&d(x), &d(y)), d(want), "{x}^{y}");
    }
}

/// The logarithm splits off the power of ten. The leading zeros of its
/// operand used to ask for 100,000 places, and each of these took seconds.
#[test]
fn tiny_operands_of_logarithms() {
    for mode in [Rounding::Floor, Rounding::HalfEven, Rounding::Ceiling] {
        let mut cx = Context::DEFAULT.with_rounding(mode);
        assert_eq!(cx.log_base(&d("1E-3000"), &d("1E-100000")), d("0.03"));
        assert_eq!(cx.log_base(&d("8E-150000"), &d("4E-100000")), d("1.5"));
        assert_eq!(cx.pow(&d("4E-100000"), &d("1.5")), d("8E-150000"));
        assert_eq!(cx.pow(&d("4E-100000"), &d("-1.5")), d("1.25E+149999"));
    }
    // (1 - 10^-70)^1100 is 1 - 1100E-70 and a small positive rest.
    let nines = d(&format!("{}E-100000", "9".repeat(70)));
    for (mode, last) in [(Rounding::Down, "890"), (Rounding::Up, "891")] {
        let mut cx = Context::new(69).unwrap().with_rounding(mode);
        let want = format!("{}{last}E-109923069", "9".repeat(66));
        assert_eq!(cx.powi(&nines, 1100), d(&want), "{mode:?}");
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
