//! Short literals and long operands must not cost more than their answer.
//!
//! Several cases here took from seconds to minutes before their fast paths.
//! Values are checked exactly, and no test depends on a clock.

#![cfg(feature = "alloc")]
#![allow(clippy::unwrap_used, reason = "literals in this file are valid")]

use decimal::{Context, ConversionError, Decimal, ExactDivisionError, Rounding, Status};

/// Parse a literal known to be valid.
fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

/// Parse a list of valid literals.
fn list(xs: &[&str]) -> Vec<Decimal> {
    xs.iter().map(|x| d(x)).collect()
}

#[test]
fn norms_ignore_the_width_of_the_gap() {
    let xs = list(&["7e4900000", "3"]);
    let (up, flags) = Decimal::norm_l2_round(&xs, Rounding::Up).unwrap();
    assert_eq!(up, d("7.000000000000001e4900000"));
    assert_eq!(flags, Status::INEXACT | Status::ROUNDED);
    let (down, flags) = Decimal::norm_l2_round(&xs, Rounding::Down).unwrap();
    assert_eq!(down.to_string(), "7.000000000000000E+4900000");
    assert_eq!(flags, Status::INEXACT | Status::ROUNDED);

    // The mean of squares is 2 * 10^9800000 plus a nonzero tail.
    let xs = list(&["2e4900000", "1"]);
    let (rms, _) = Decimal::rms_round(&xs, Rounding::Floor).unwrap();
    assert_eq!(rms, d("1.414213562373095e4900000"));
    // The same span is still out of range for an exact expansion.
    let xs = list(&["1e5000000", "1"]);
    assert_eq!(Decimal::norm_l2(&xs), Err(ConversionError::Range));
}

#[test]
fn exact_norms_of_sparse_squares() {
    // 10^400000 + 2*10^200000 + 1 is the square of 10^200000 + 1.
    let xs = list(&["1e200000", "1e100000", "1e100000", "1"]);
    let root = Decimal::norm_l2_exact(&xs).unwrap();
    assert_eq!(root, d("1e200000") + Decimal::ONE);
    let xs = list(&["1e200000", "1e100000", "1"]);
    assert_eq!(Decimal::norm_l2_exact(&xs), Err(ConversionError::Inexact));
}

#[test]
fn distant_terms_decide_ties_and_directions() {
    // Each mean of two is a midpoint at three digits, moved by the tail.
    for (head, tail, expected) in [
        ("2010e900000", "0", "1.00e900003"),
        ("2010e900000", "1e-900000", "1.01e900003"),
        ("2010e900000", "-1e-900000", "1.00e900003"),
        ("2030e900000", "0", "1.02e900003"),
        ("2030e900000", "1e-900000", "1.02e900003"),
        ("2030e900000", "-1e-900000", "1.01e900003"),
        ("-2030e900000", "1e-900000", "-1.01e900003"),
    ] {
        let mut cx = Context::new(3).unwrap();
        let mean = cx.mean(&list(&[head, tail])).unwrap();
        assert_eq!(mean, d(expected), "{head} {tail}");
        let weights = list(&["0.5", "0.5"]);
        let weighted = cx.weighted_mean(&list(&[head, tail]), &weights).unwrap();
        assert_eq!(weighted, mean, "{head} {tail}");
        assert_eq!(cx.status(), Status::INEXACT | Status::ROUNDED);
    }
}

#[test]
fn iterator_sums_match_repeated_addition() {
    // Fifty large terms and then one at the far end.
    let mut xs = vec![d("3")];
    xs.extend((0..50).map(|_| d("7e900000")));
    let sum: Decimal = xs.iter().sum();
    assert_eq!(sum, d("350e900000") + d("3"));
    for list in [
        list(&["1e5000", "-1e5000", "-0"]),
        list(&["-0", "-0e-5000", "-0e5000"]),
        list(&["1e5000", "2", "-1e5000", "-2.00"]),
        list(&["1e9999000", "1e-5000", "2"]),
        list(&["1e5000", "NaN12", "1"]),
        list(&["1e5000", "1", "Infinity", "1e-9000"]),
    ] {
        let fold = list[1..].iter().fold(list[0].clone(), |x, y| x + y);
        let sum: Decimal = list.iter().sum();
        assert!(sum.total_cmp(&fold).is_eq(), "{list:?}");
        let sum: Decimal = list.iter().cloned().sum();
        assert!(sum.total_cmp(&fold).is_eq(), "{list:?}");
    }
}

#[test]
fn remainders_without_the_quotient() {
    // 10^k = 1 mod 3 and 10^k = 4 mod 7 for k = 4 mod 6.
    assert_eq!(d("7e9999990") % d("3"), Decimal::ONE);
    assert_eq!(d("-1e9999994") % d("7"), -Decimal::from(10u8 % 7 + 1));
    assert_eq!(
        d("-1e9999994").checked_rem_euclid(&d("7")),
        Ok(Decimal::from(3))
    );
    assert_eq!(d("1e9999990").checked_is_multiple_of(&d("0.01")), Ok(true));
    let rest = d("5e9999990") % d("0.01");
    assert_eq!((rest.is_zero(), rest.scale()), (true, 2));
    // A finite context still rejects a quotient that it cannot hold.
    let mut cx = Context::DEFAULT;
    assert!(cx.rem(&d("7e9999990"), &d("3")).is_nan());
    assert_eq!(
        cx.status(),
        Status::DIVISION_IMPOSSIBLE | Status::INVALID_OPERATION
    );
}

#[test]
fn ratios_and_exact_quotients_cancel_only_twos_and_fives() {
    let (n, k) = d("7e-300000").to_ratio().unwrap();
    assert_eq!(n, 7.into());
    assert_eq!(k.trailing_zeros(), Some(300_000));
    let (n, k) = d("-1250e-5").to_ratio().unwrap();
    assert_eq!((n, k), ((-1).into(), 80u8.into()));

    let long = d(&"7".repeat(20_000));
    let divisor = d(&format!("{}1", "3".repeat(10_000)));
    let product = &long * &divisor;
    assert_eq!(product.checked_div_exact(&divisor), Ok(long.clone()));
    assert_eq!(
        long.checked_div_exact(&divisor),
        Err(ExactDivisionError::NonTerminating)
    );
    let scaled = &divisor * d("6.25");
    assert_eq!(product.checked_div_exact(&scaled), Ok(long * d("0.16")));
}

#[test]
fn fixed_point_zeros_are_text() {
    let s = format!("{:.2}", d("-12e3000000"));
    assert_eq!(s.len(), 1 + 2 + 3_000_000 + 3);
    assert!(s.starts_with("-1200") && s.ends_with("00.00"));
    assert_eq!(format!("{:.3}", d("1.5")), "1.500");
    assert_eq!(format!("{:+010.1}", d("25")), "+0000025.0");
    assert_eq!(format!("{:.2}", d("0e5")), "0.00");
    // Beyond the coefficient limit the exponent is kept.
    assert_eq!(format!("{:.2}", d("1e9999997")).len(), 9_999_998 + 3);
    assert_eq!(format!("{:.2}", d("1e9999998")), "1E+9999998");
}

#[test]
fn roots_read_only_the_digits_they_need() {
    let mut cx = Context::DEFAULT;
    let long = d(&format!("2.{}", "0".repeat(100_000)));
    assert_eq!(cx.sqrt(&long), d("1.414213562373095"));
    // One distant digit decides a directed root and its status.
    let four = format!("4.{}", "0".repeat(100_000));
    let above = d(&format!("{four}1"));
    let mut root = Context::DEFAULT;
    assert_eq!(root.sqrt(&d(&four)).to_string(), "2.000000000000000");
    assert_eq!(root.clear_status(), Status::ROUNDED);
    assert_eq!(root.sqrt(&above).to_string(), "2.000000000000000");
    assert_eq!(root.clear_status(), Status::ROUNDED | Status::INEXACT);
    let (up, _) = {
        let mut up = Context::DEFAULT;
        (up.sqrt_round(&above, Rounding::Up), up.status())
    };
    assert_eq!(up, d("2.000000000000001"));
    let eight = d(&format!("8.{}1", "0".repeat(100_000)));
    let mut up = Context::DEFAULT.with_rounding(Rounding::Ceiling);
    assert_eq!(up.cbrt(&eight), d("2.000000000000001"));
}

/// The same function through the direct evaluation, which a context takes
/// when its precision is at least half the operand's length.
#[test]
fn functions_of_long_operands_match_the_direct_evaluation() {
    type Function = fn(&mut Context, &Decimal) -> Decimal;
    let functions: [(&str, Function); 10] = [
        ("ln", |c, x| c.ln(x)),
        ("log10", |c, x| c.log10(x)),
        ("sin", |c, x| c.sin(x)),
        ("cos", |c, x| c.cos(x)),
        ("tan", |c, x| c.tan(x)),
        ("asin", |c, x| c.asin(x)),
        ("acos", |c, x| c.acos(x)),
        ("atan", |c, x| c.atan(x)),
        ("pow 1.5", |c, x| c.pow(x, &Decimal::new(15, 1))),
        ("pow -1234.5", |c, x| c.pow(x, &Decimal::new(-12345, 1))),
    ];
    let noise = "8309".repeat(80);
    let zeros = "0".repeat(60);
    let nines = "9".repeat(60);
    for x in [
        format!("0.7{noise}"),
        format!("0.{nines}{noise}"),
        format!("0.{zeros}{noise}"),
        format!("1.{zeros}{noise}"),
        format!("3.{noise}"),
        // pi/2 to sixty places leaves a cosine near 10^-60.
        format!("1.570796326794896619231321691639751442098584699687552910487472{noise}"),
    ] {
        for x in [d(&x), -d(&x)] {
            for (name, f) in functions {
                // The base of a power and a logarithm must be positive, and
                // an inverse function has a bounded domain.
                let mut wide = Context::new(200).unwrap();
                let exact = f(&mut wide, &x);
                for mode in [Rounding::HalfEven, Rounding::Floor, Rounding::Ceiling] {
                    for p in [1, 7, 16, 34] {
                        let mut cx = Context::new(p).unwrap().with_rounding(mode);
                        let z = f(&mut cx, &x);
                        if exact.is_nan() {
                            assert!(z.is_nan(), "{name} {x}");
                            continue;
                        }
                        // Logarithms always round to nearest.
                        let mode = if name.starts_with("lo") || name == "ln" {
                            Rounding::HalfEven
                        } else {
                            mode
                        };
                        let mut once = Context::new(p).unwrap().with_rounding(mode);
                        assert_eq!(z, once.round(&exact), "{name} p={p} {mode:?} {x}");
                        assert_eq!(cx.status(), Status::INEXACT | Status::ROUNDED);
                    }
                }
            }
        }
    }
}

#[test]
fn functions_accept_operands_beyond_the_work_limit() {
    // The operand alone has more digits than the largest workspace.
    let x = d(&format!("0.5{}1", "0".repeat(150_000)));
    let half = d("0.5");
    let (mut a, mut b) = (Context::DEFAULT, Context::DEFAULT);
    assert_eq!(a.sin(&x), b.sin(&half));
    assert_eq!(a.atan(&x), b.atan(&half));
    assert_eq!(a.ln(&x), b.ln(&half));
    assert_eq!(a.asin(&x), b.asin(&half));
}

/// The cost of a conversion must follow the precision, not the exponent.
#[test]
fn functions_accept_the_smallest_exponents() {
    type Function = fn(&mut Context, &Decimal) -> Decimal;
    const ONE: [&str; 3] = [
        "1.000000000000000",
        "0.9999999999999999",
        "1.000000000000001",
    ];
    // Every function with one operand is here except gamma. The expected
    // values are to nearest, just inside and just outside.
    let same: [(&str, Function); 12] = [
        ("sin", |c, x| c.sin(x)),
        ("tan", |c, x| c.tan(x)),
        ("asin", |c, x| c.asin(x)),
        ("atan", |c, x| c.atan(x)),
        ("sinh", |c, x| c.sinh(x)),
        ("tanh", |c, x| c.tanh(x)),
        ("asinh", |c, x| c.asinh(x)),
        ("atanh", |c, x| c.atanh(x)),
        ("exp_m1", |c, x| c.exp_m1(x)),
        ("ln_1p", |c, x| c.ln_1p(x)),
        ("atan2", |c, x| c.atan2(x, &Decimal::ONE)),
        ("hypot", |c, x| c.hypot(x, &Decimal::ZERO)),
    ];
    let one: [(&str, Function); 6] = [
        ("cos", |c, x| c.cos(x)),
        ("cosh", |c, x| c.cosh(x)),
        ("cos_pi", |c, x| c.cos_pi(x)),
        ("exp", |c, x| c.exp(x)),
        ("exp2", |c, x| c.exp2(x)),
        ("erfc", |c, x| c.erfc(x)),
    ];
    for e in ["-20000", "-999999999999999"] {
        let x = d(&format!("1e{e}"));
        for p in [16, 100] {
            for (name, f) in same {
                let z = f(&mut Context::new(p).unwrap(), &x);
                assert_eq!(z, x, "{name} 1e{e} p={p}");
            }
            for (name, f) in one {
                let z = f(&mut Context::new(p).unwrap(), &x);
                assert_eq!(z, Decimal::ONE, "{name} 1e{e} p={p}");
            }
        }
        // Directed modes still see on which side of one the result lies.
        let at = |mode: Rounding, f: Function, x: &Decimal| {
            f(&mut Context::DEFAULT.with_rounding(mode), x).to_string()
        };
        assert_eq!(at(Rounding::Ceiling, |c, x| c.exp2(x), &x), ONE[2]);
        assert_eq!(at(Rounding::Floor, |c, x| c.exp2(x), &x), ONE[0]);
        assert_eq!(at(Rounding::Ceiling, |c, x| c.exp2(x), &-&x), ONE[0]);
        assert_eq!(at(Rounding::Floor, |c, x| c.exp2(x), &-&x), ONE[1]);

        let scaled = |digits: &str| d(&format!("{digits}e{e}"));
        let mut cx = Context::DEFAULT;
        assert_eq!(cx.erf(&x), scaled("1.128379167095513"));
        assert_eq!(cx.sin_pi(&x), scaled("3.141592653589793"));
        assert_eq!(cx.acos(&x), d("1.570796326794897"));
        assert_eq!(cx.acos(&-&x), d("1.570796326794897"));
        assert_eq!(cx.pow(&d("0.5"), &x), Decimal::ONE);
    }
}

/// Zeros after the last significant digit must not reach the power of five.
#[test]
fn functions_ignore_the_length_of_trailing_zeros() {
    let long = d(&format!("0.5{}", "0".repeat(200_000)));
    let half = d("0.5");
    let (mut a, mut b) = (Context::new(100).unwrap(), Context::new(100).unwrap());
    assert_eq!(a.exp(&long), b.exp(&half));
    assert_eq!(a.erf(&long), b.erf(&half));
    assert_eq!(a.acos(&long), b.acos(&half));
}
