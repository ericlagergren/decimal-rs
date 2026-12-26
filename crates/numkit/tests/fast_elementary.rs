//! Boundaries of the fast elementary kernels and the high-precision
//! workspace. Reference digits come from mpmath 1.3.0.
#![allow(clippy::unwrap_used, reason = "literals in this file are valid")]

use numkit::{Bid32, Bid64, Bid256, Context, Decimal, Rounding, Scaled256, Status};

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Down,
    Rounding::Up,
    Rounding::Ceiling,
    Rounding::Floor,
    Rounding::ZeroFiveUp,
];

/// Parse a literal in a test.
fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

/// These intervals used to straddle a rounding boundary of the 128-place
/// workspace and returned NaN with INSUFFICIENT_STORAGE.
#[test]
fn decided_at_70_digits() {
    let inexact = Status::INEXACT | Status::ROUNDED;
    let near_ten = "-9999999999999999999999999999999999999999999999999999999999999999999999E-69";
    let (z, f) = near_ten
        .parse::<Bid256>()
        .unwrap()
        .sin_pi_round(Rounding::Down);
    let want = "3.141592653589793238462643383279502884197169399375105820974944592307816E-69";
    assert_eq!((z, f), (want.parse().unwrap(), inexact));

    let small = "52166239785747429687385626645688277754917411026779401E-111"
        .parse::<Bid256>()
        .unwrap();
    let (z, f) = small.exp_m1_round(Rounding::ZeroFiveUp);
    let want = "5.216623978574742968738562664568827775491741102677940100000136065828669E-59";
    assert_eq!((z, f), (want.parse().unwrap(), inexact));
    let (z, f) = small.ln_1p_round(Rounding::ZeroFiveUp);
    let want = "5.216623978574742968738562664568827775491741102677940099999863934171331E-59";
    assert_eq!((z, f), (want.parse().unwrap(), inexact));
}

/// An exactly representable result must not depend on the side from which
/// the approximation reaches it.
#[test]
fn exact_results_in_every_direction() {
    for p in [2, 7, 16, 20, 34, 40, 70, 71, 200] {
        for mode in MODES {
            let mut cx = Context::new(p).unwrap().with_rounding(mode);
            for (x, y, z) in [
                ("4", "1.5", "8"),
                ("1024", "0.3", "8"),
                ("16", "0.25", "2"),
                ("0.0001", "0.75", "0.001"),
            ] {
                assert_eq!(cx.pow(&d(x), &d(y)), d(z), "{x}^{y} {mode:?} p={p}");
            }
            for (x, b, z) in [("9", "3", "2"), ("2", "4", "0.5"), ("27", "9", "1.5")] {
                assert_eq!(cx.log_base(&d(x), &d(b)), d(z), "{x} {b} {mode:?} p={p}");
            }
        }
    }
}

/// A base just above nine makes log_base(3) just less than one half.
/// The deciding digit is far beyond a retry sized for 3 alone.
#[test]
fn log_base_retries_with_both_operands() {
    let base = d(&format!("9.{}1", "0".repeat(180)));
    // At p=4 the first two rounded logarithms divide to exactly 0.5.
    // At p=7 the quotient has guard digits close to the boundary.
    for p in [4, 7, 17, 71] {
        let mut cx = Context::new(p).unwrap().with_rounding(Rounding::Floor);
        let want = d(&format!("0.4{}", "9".repeat(p - 1)));
        assert_eq!(cx.log_base(&d("3"), &base), want, "p={p}");
        assert_eq!(cx.status(), Status::INEXACT | Status::ROUNDED);
    }
}

#[test]
fn log_base_accepts_a_large_base_in_a_narrow_result_context() {
    let mut cx = Context::new(7).unwrap().with_exponents(-99, 99).unwrap();
    assert_eq!(cx.log_base(&d("3"), &d("1e1000000")), d("4.771213e-7"));
    assert_eq!(cx.status(), Status::INEXACT | Status::ROUNDED);
}

/// A deviation from one below all guard digits still selects the direction.
#[test]
fn powers_next_to_exact_values() {
    let mut cx = Context::new(22).unwrap().with_rounding(Rounding::Up);
    let z = cx.exp2(&d("76173954E-65"));
    assert_eq!(z.to_string(), "1.000000000000000000001");
    let x = d("1000000000000000000000000000000000000000000000000000000000000000000000510E-72");
    for (mode, want) in [
        (Rounding::Ceiling, "2.0000000000000000000000000001"),
        (Rounding::Down, "2.0000000000000000000000000000"),
    ] {
        let mut cx = Context::new(29).unwrap().with_rounding(mode);
        assert_eq!(cx.exp2(&x).to_string(), want);
    }
}

/// The gamma function next to a factorial.
#[test]
fn gamma_next_to_an_integer() {
    let x = d(&format!("1{}725E-126", "0".repeat(123)));
    let mut cx = Context::new(70).unwrap().with_rounding(Rounding::Down);
    assert_eq!(cx.gamma(&x), d(&format!("{}E-70", "9".repeat(70))));
}

/// The operand has more bits than the kernel for this precision.
#[test]
fn long_operand_below_one() {
    let mut cx = Context::new(25).unwrap().with_rounding(Rounding::Down);
    let x = d(&format!("{}E-58", "9".repeat(58)));
    assert_eq!(cx.ln_1p(&x), d("0.6931471805599453094172321"));
}

/// Tininess is decided before rounding, also when the result rounds up to
/// the least normal number.
#[test]
fn underflow_at_the_least_normal_number() {
    let mut cx = Context::new(31)
        .unwrap()
        .with_rounding(Rounding::Ceiling)
        .with_exponents(-20, 20)
        .unwrap();
    let x = d(&format!("{}E-34", "9".repeat(32)));
    let y = d(&format!("{}E-43", "9".repeat(44)));
    assert_eq!(cx.pow(&x, &y), d("1E-20"));
    assert!(
        cx.status()
            .contains(Status::SUBNORMAL | Status::UNDERFLOW | Status::INEXACT)
    );
}

/// A power too close to one to show its distance keeps the sign of an odd
/// exponent, and directed rounding still sees the side.
#[test]
fn negative_base_next_to_one() {
    for zeros in [20, 60, 90, 300] {
        let above = d(&format!("-1.{}1", "0".repeat(zeros)));
        let below = d(&format!("-0.{}", "9".repeat(zeros)));
        for p in [7, 16, 50, 80].into_iter().filter(|p| *p < zeros) {
            let mut cx = Context::new(p).unwrap();
            for (x, y, want) in [(&above, "3", -1), (&above, "4", 1), (&below, "-7", -1)] {
                assert_eq!(cx.pow(x, &d(y)), Decimal::from(want), "{zeros} {p}");
            }
            let mut cx = cx.with_rounding(Rounding::Up);
            let unit = Decimal::from(-1);
            assert!(cx.pow(&above, &d("3")) < unit);
            assert_eq!(cx.pow(&below, &d("3")), unit);
        }
    }
}

/// One digit leaves few spare places to separate the angle from the pole.
#[test]
fn tangent_next_to_a_pole() {
    let mut cx = Context::new(1).unwrap();
    let x = d("1.57079632679489661923132169163975144209858469968755289999999999999999999999999");
    assert_eq!(cx.tan(&x), d("1E+53"));
    assert!(!cx.status().contains(Status::INSUFFICIENT_STORAGE));
}

/// Results beyond the format's range keep their conditions.
#[test]
fn range_conditions() {
    let x = "1000".parse::<Bid64>().unwrap();
    let (z, f) = x.exp_round(Rounding::HalfEven);
    assert!(z.is_infinite() && f.contains(Status::OVERFLOW | Status::INEXACT));
    let (z, f) = (-x).exp_round(Rounding::Up);
    assert!(!z.is_zero() && f.contains(Status::UNDERFLOW | Status::SUBNORMAL));
    let (z, _) = "50".parse::<Bid32>().unwrap().tanh_round(Rounding::Down);
    assert_eq!(z, "0.9999999".parse().unwrap());
    // A runtime scale shows whether a result was taken as an integer.
    let z = "101.9658750670934898".parse::<Scaled256>().unwrap();
    assert_eq!(z.try_tanh().unwrap().to_string(), "1");
}

/// Leading and trailing digits at 1500 places, beyond every word kernel.
#[test]
fn high_precision_digits() {
    let mut cx = Context::new(1500).unwrap();
    let x = d("2.5");
    for (z, head, tail) in [
        (
            cx.exp(&x),
            "12.18249396070347343",
            "938272647290850525678153",
        ),
        (
            cx.ln(&x),
            "0.916290731874155065",
            "920733227968703660741521",
        ),
        (
            cx.sin(&x),
            "0.598472144103956494",
            "905655485960087788626967",
        ),
        (
            cx.atan(&x),
            "1.190289949682531732",
            "865460636126554147489838",
        ),
    ] {
        let s = z.to_string();
        assert!(s.starts_with(head) && s.ends_with(tail), "{s}");
    }
}

/// Rounding a longer result gives the shorter one, across the packed
/// constants, all kernel widths and the workspace.
#[test]
fn precisions_agree() {
    for x in ["0.7", "3.25", "0.999999999999", "17.125"] {
        let x = d(x);
        let mut wide = Context::new(400).unwrap();
        let reference = [
            wide.exp(&x),
            wide.ln(&x),
            wide.sin(&x),
            wide.cos(&x),
            wide.atan(&x),
        ];
        for p in [1, 6, 7, 16, 17, 33, 34, 35, 69, 70, 71, 100, 250] {
            let mut cx = Context::new(p).unwrap();
            let got = [cx.exp(&x), cx.ln(&x), cx.sin(&x), cx.cos(&x), cx.atan(&x)];
            for (g, r) in got.iter().zip(&reference) {
                assert_eq!(g, &cx.round(r), "x={x} p={p}");
            }
        }
    }
}
