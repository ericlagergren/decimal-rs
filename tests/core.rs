//! Arithmetic, conversion and rounding regressions.

use decimal::{BigInt, BigUint, Context, ConversionError, Decimal, Rounding, Status};

fn d(s: &str) -> Decimal {
    s.parse().unwrap()
}

#[test]
fn borrowed_large_coefficients() {
    let mut c = Context::new(180).unwrap();
    let digits = "1234567890".repeat(10);
    let x = d(&format!("-{digits}.1200"));
    assert_eq!(x.to_string(), format!("-{digits}.1200"));
    assert_eq!(format!("{x:.2}"), format!("-{digits}.12"));
    assert_eq!(format!("{x:.4E}"), "-1.2346E99");
    assert_eq!(x.digits().count(), 104);
    let parts = x.decompose().unwrap();
    assert_eq!(BigUint::from_bytes_be(&parts.coefficient), x.coefficient());
    assert!(parts.negative);
    assert_eq!(parts.exponent, -4);
    let base = "1".repeat(70);
    let even = d(&format!("{base}0"));
    assert!(even.is_even());
    assert!(d(&base).is_odd());
    // Exercise both alignment directions and the equal-exponent case.
    for (a, b) in [
        (format!("{base}9"), base.clone()),
        (format!("{base}9.0"), base.clone()),
        (format!("{base}9"), format!("{base}.0")),
    ] {
        let (q, r) = c.div_rem(&d(&a), &d(&b));
        assert_eq!((q, r), (Decimal::from(10), Decimal::from(9)));
    }
    let y = d(&format!("{base}0"));
    let dividend = d(&format!("{base}9"));
    assert_eq!(c.rem_near(&dividend, &y), Decimal::from(9));
    assert_eq!(c.rem_near(&d(&base), &d(&format!("{base}.1"))), d("-0.1"));
    assert_eq!(x.to_string(), format!("-{digits}.1200"));
}

#[test]
fn literal_and_display() {
    for s in [
        "0",
        "-0",
        "0.00",
        "-0.000",
        "1E+10",
        "1.00E-25",
        "NaN999",
        "sNaN2",
        "-Infinity",
        "-sNaN77",
        "340282366920938463463374607431768211456",
    ] {
        let v = d(s);
        assert_eq!(v.to_string(), s);
        assert!(v.total_cmp(&d(&v.to_string())).is_eq());
    }
    for bad in [
        "",
        "e10",
        "1e-",
        "1e 1",
        ".",
        " 1",
        "1 ",
        "1_0",
        "NaN-1",
        "-+1",
        "+",
        "0x1",
        "1.2.3",
        "ñ",
        "NaN∞",
        "1e9223372036854775807",
    ] {
        assert!(bad.parse::<Decimal>().is_err(), "{bad}")
    }
    assert_eq!(format!("{:+09.2}", d("9.995")), "+00010.00");
    assert_eq!(format!("{:.3e}", d("9999.9")), "1.000e4");
    assert_eq!(format!("{:E}", d("-0.12300")), "-1.2300E-1");
    assert_eq!(d("1E-7").to_engineering_string(), "100E-9");
}

#[test]
fn promotion_and_compaction() {
    let mut c = Context::UNLIMITED;
    let max = Decimal::from(u128::MAX);
    let above = c.add(&max, &Decimal::ONE);
    assert_eq!(above.mantissa(), None);
    assert_eq!(c.sub(&above, &Decimal::ONE).mantissa(), Some(u128::MAX));
    let square = c.mul(&above, &above);
    assert_eq!(c.div(&square, &above), above);
    for n in [38, 39, 40, 50, 120, 1000, 10000] {
        let v = d(&"9".repeat(n));
        assert_eq!(v.precision(), n);
        assert_eq!(c.add(&v, &Decimal::ONE).precision(), n + 1)
    }
}

#[test]
fn zero_and_total_order() {
    let values = [
        "-NaN9",
        "-NaN",
        "-sNaN",
        "-Infinity",
        "-1",
        "-1.0",
        "-0",
        "-0.00",
        "0.00",
        "0",
        "1.0",
        "1",
        "Infinity",
        "sNaN",
        "NaN",
        "NaN9",
    ];
    for pair in values.windows(2) {
        assert!(d(pair[0]).total_cmp(&d(pair[1])).is_lt(), "{pair:?}")
    }
    assert_eq!(d("-0.00"), Decimal::ZERO);
    assert_ne!(Decimal::NAN, Decimal::NAN);
    assert!(d("1.0").same_quantum(&d("0.0")));
    assert!(!d("1.0").same_quantum(&Decimal::ONE));
}

#[test]
fn rounded_once() {
    let mut c = Context::new(3).unwrap().with_exponents(-2, 2).unwrap();
    assert_eq!(c.fma(&d("999"), &d("2"), &d("-1997")), Decimal::ONE);
    assert!(c.clear_status().is_empty());
    assert_eq!(c.round(&d("0.000250001")).to_string(), "0.0003");
    assert_eq!(
        c.clear_status(),
        Status::INEXACT | Status::ROUNDED | Status::SUBNORMAL | Status::UNDERFLOW
    );
    assert_eq!(c.quantize(&d("9.99"), 1).to_string(), "10.0");
    assert_eq!(c.clear_status(), Status::ROUNDED | Status::INEXACT);
    assert_eq!(c.quantize(&d("0.00005"), 4).to_string(), "0.0000");
    assert_eq!(c.clear_status(), Status::ROUNDED | Status::INEXACT);
    assert!(c.quantize(&d("99.99"), 1).is_nan());
    assert_eq!(c.status(), Status::INVALID_OPERATION);
}

#[test]
fn exponent_gaps() {
    let mut c = Context::new(3).unwrap().with_rounding(Rounding::Floor);
    let tiny = d("1E-999999999999999999");
    assert_eq!(c.sub(&Decimal::ONE, &tiny).to_string(), "0.999");
    assert_eq!(c.add(&d("1.015"), &tiny).to_string(), "1.01");
    c.rounding = Rounding::HalfEven;
    assert_eq!(c.add(&d("1.005"), &tiny).to_string(), "1.01");
    assert_eq!(c.sub(&d("1.015"), &tiny).to_string(), "1.01");
    assert_eq!(c.div_int(&tiny, &d("1E+999999999999999999")), Decimal::ZERO);
    assert_eq!(c.rem(&tiny, &Decimal::ONE), tiny);
}

#[test]
fn sticky_and_traps() {
    let mut c = Context::DECIMAL32;
    assert_eq!(c.div(&Decimal::ONE, &Decimal::ZERO), Decimal::INFINITY);
    assert_eq!(c.check(), Err(Status::DIVISION_BY_ZERO));
    let _ = c.div(&Decimal::ONE, &Decimal::from(3));
    assert!(
        c.clear_status()
            .contains(Status::DIVISION_BY_ZERO | Status::INEXACT | Status::ROUNDED)
    );
    assert_eq!(c.check(), Ok(()));
    assert_eq!(c.add(&d("NaN4"), &d("-sNaN2")).to_string(), "-NaN2");
    assert_eq!(c.clear_status(), Status::INVALID_OPERATION);
    assert!(
        c.fma(&Decimal::INFINITY, &Decimal::ZERO, &Decimal::NAN)
            .is_nan()
    );
    assert_eq!(c.clear_status(), Status::INVALID_OPERATION);
}

#[test]
fn exact_and_preferred_quotients() {
    let mut c = Context::new(80).unwrap();
    for (a, b, want) in [
        (
            "6.3055268112426916680E+47",
            "2E+29",
            "3152763405621345834.0",
        ),
        (
            "3.9606691704685652902050221738040381920E+81",
            "4E+21",
            "9.901672926171413225512555434510095480E+59",
        ),
        ("1.00", "2", "0.50"),
        ("1", "8", "0.125"),
    ] {
        assert_eq!(c.div(&d(a), &d(b)).to_string(), want);
        assert!(c.clear_status().is_empty())
    }
    let mut e = Context::UNLIMITED;
    assert_eq!(e.div(&d("1"), &d("40")).to_string(), "0.025");
    assert!(e.div(&Decimal::ONE, &Decimal::from(3)).is_nan());
    assert_eq!(e.clear_status(), Status::INVALID_OPERATION);
    assert_eq!(e.div_rem(&d("-13"), &d("4")), (d("-3"), d("-1")));
    let mut c = Context::DECIMAL128;
    assert_eq!(
        c.div(&Decimal::ONE, &d("10000000000000000000000000000000000000")),
        d("1E-37")
    );
}

#[test]
fn exact_conversions() {
    for v in [
        0.0,
        -0.0,
        0.1,
        -0.125,
        f64::from_bits(1),
        f64::MAX,
        f64::MIN,
        f64::INFINITY,
        f64::NEG_INFINITY,
        core::f64::consts::PI,
    ] {
        let (z, exact) = Decimal::from(v).to_f64();
        assert!(exact);
        assert_eq!(z.to_bits(), v.to_bits())
    }
    assert_eq!(d("0.1").to_f64(), (0.1, false));
    assert_eq!(
        d("-0.125").to_ratio().unwrap(),
        (BigInt::from(-1), BigUint::from(8u8))
    );
    assert_eq!(i128::try_from(&Decimal::from(i128::MIN)), Ok(i128::MIN));
    assert_eq!(u128::try_from(&Decimal::from(u128::MAX)), Ok(u128::MAX));
    assert_eq!(u64::try_from(&d("0.5")), Err(ConversionError::Inexact));
    assert_eq!(u64::try_from(&d("-1")), Err(ConversionError::Range));
    assert_eq!(d("-1.99").to_bigint().unwrap(), BigInt::from(-1));
    assert_eq!(i64::try_from(&d("-0E+999999999999999999")), Ok(0))
}

#[test]
fn database() {
    for s in [
        "-0.00",
        "-NaN",
        "-Infinity",
        "-123456789012345.67",
        "12345678901234567890123456789.01",
        "1E-2147483648",
    ] {
        let x = d(s);
        assert_eq!(
            Decimal::compose(&x.decompose().unwrap())
                .unwrap()
                .to_string(),
            s
        )
    }
    assert_eq!(d("1E+2147483648").decompose(), Err(ConversionError::Range));
    assert_eq!(
        d("1E+131072").postgres_text(None),
        Err(ConversionError::Range)
    );
    assert_eq!(
        d("1E-1000000")
            .postgres_text(Some(Rounding::Ceiling))
            .unwrap(),
        "1E-16383"
    );
}

#[test]
fn elementary_functions() {
    let mut c = Context::new(34).unwrap();
    for (v, want) in [
        (c.pi(), "3.141592653589793238462643383279503"),
        (c.e(), "2.718281828459045235360287471352662"),
        (
            c.sqrt(&Decimal::from(2)),
            "1.414213562373095048801688724209698",
        ),
        (
            c.ln(&Decimal::from(2)),
            "0.6931471805599453094172321214581766",
        ),
        (c.sin(&Decimal::ONE), "0.8414709848078965066525023216302990"),
        (c.cos(&Decimal::ONE), "0.5403023058681397174009366074429766"),
        (
            c.atan2(&Decimal::ONE, &-Decimal::ONE),
            "2.356194490192344928846982537459627",
        ),
    ] {
        assert_eq!(v.to_string(), want)
    }
    assert_eq!(
        c.hypot(&Decimal::from(3), &Decimal::from(4)),
        Decimal::from(5)
    );
    assert_eq!(c.log10(&d("1.000E+700")), Decimal::from(700));
    assert_eq!(
        c.pow(&d("-3"), &d("-3")),
        d("-0.03703703703703703703703703703703704")
    );
    assert_eq!(c.atan2(&d("-0"), &Decimal::ONE).to_string(), "-0");
    assert!(c.asin(&d("1.000000000000000000001")).is_nan());
}

#[test]
fn continued_fractions_and_series() {
    use decimal::{Factors, Term};
    let mut c = Context::default();
    let terms = core::iter::repeat_n(
        Term {
            a: Decimal::ONE,
            b: Decimal::ONE,
        },
        200,
    );
    let phi = d("1.618033988749895");
    assert_eq!(c.wallis(terms.clone()), Some(phi.clone()));
    assert_eq!(c.lentz(terms), Some(phi));
    assert_eq!(c.wallis([]), None);
    assert_eq!(
        c.wallis([Term {
            a: Decimal::ZERO,
            b: Decimal::from(7)
        }]),
        Some(Decimal::from(7))
    );
    let factorial = |i: u64| Factors {
        a: Decimal::ONE,
        p: Decimal::ONE,
        b: Decimal::ONE,
        q: Decimal::from(i.max(1)),
    };
    assert_eq!(c.binary_split(0..32, factorial), c.e());
    assert_eq!(c.binary_split_dynamic(128, factorial), Some(c.e()));
}

#[test]
fn power_uses_directed_rounding() {
    let mut c = Context::new(3).unwrap().with_rounding(Rounding::Ceiling);
    assert_eq!(c.sqrt(&Decimal::from(2)), d("1.41"));
    assert_eq!(c.pow(&Decimal::from(2), &d("0.5")), d("1.42"));
    assert_eq!(c.pow(&d("1.01"), &d("1E-500")), d("1.01"));
}

#[cfg(feature = "serde")]
#[test]
fn text_serde_preserves_quantum() {
    use serde::{
        Deserialize,
        de::value::{Error, StrDeserializer},
    };
    let s = StrDeserializer::<Error>::new("-0.000");
    assert_eq!(Decimal::deserialize(s).unwrap().to_string(), "-0.000");
}

#[test]
fn exact_json_numbers() {
    for (raw, want) in [
        (r#" "1\u002e2300" "#, "1.2300"),
        (" -0.00\n", "-0.00"),
        (
            "12345678901234567890.12345678901234567890",
            "12345678901234567890.12345678901234567890",
        ),
        (r#""-Infinity""#, "-Infinity"),
    ] {
        assert_eq!(
            Decimal::from_json(raw.as_bytes())
                .unwrap()
                .unwrap()
                .to_string(),
            want
        )
    }
    assert!(Decimal::from_json(b"null").unwrap().is_none());
    for raw in [
        "+1",
        "01",
        "-01",
        "1.",
        ".5",
        "1.e2",
        "1e",
        "NaN",
        "true",
        r#""\u00gg""#,
        r#""\u0031\u002""#,
    ] {
        assert!(Decimal::from_json(raw.as_bytes()).is_err(), "{raw}")
    }
}

#[test]
fn large_power_is_exact_when_it_fits() {
    let mut c = Context::new(4000).unwrap();
    let x = c.pow(&Decimal::from(2), &Decimal::from(10001));
    assert_eq!(x, Decimal::from(BigUint::from(1u8) << 10001usize));
    assert_eq!(c.status(), Status::EMPTY)
}

#[test]
fn nullable_operand() {
    let mut c = Context::DEFAULT;
    c.raise(Status::INEXACT);
    assert_eq!(
        *c.require_operand(Some(&Decimal::ONE)).unwrap(),
        Decimal::ONE
    );
    assert!(c.require_operand(None).unwrap_err().is_nan());
    assert_eq!(c.status(), Status::INEXACT | Status::INVALID_OPERATION);
}

#[test]
fn context_precision_bounds() {
    use decimal::{MAX_PRECISION, Simplified};

    assert!(Context::new(0).is_err());
    assert_eq!(Context::new(1).unwrap().precision(), 1);
    assert!(Context::new(MAX_PRECISION + 1).is_err());
    assert!(Context::new(usize::MAX).is_err());
    let mut c = Context::new(MAX_PRECISION).unwrap();
    assert_eq!(c.precision(), MAX_PRECISION);
    assert_eq!(c.rounding, Rounding::HalfEven);
    assert_eq!(
        c.exponents(),
        (-decimal::MAX_EXPONENT, decimal::MAX_EXPONENT)
    );
    assert_eq!(c.exp(&d("-Infinity")), Decimal::ZERO);
    assert_eq!(c.ln(&Decimal::ONE), Decimal::ZERO);
    assert_eq!(
        c.simplified(Simplified::Log10(&Decimal::ONE)),
        Decimal::ZERO
    );
    // The subset needs three extra working digits for this exponent.
    assert_eq!(c.simplified(Simplified::Pow(&d("2"), &d("12"))), d("4096"));
    assert_eq!(c.clear_status(), Status::EMPTY);
    assert!(c.simplified(Simplified::Ln(&Decimal::ZERO)).is_nan());
    assert_eq!(c.status(), Status::INVALID_OPERATION);
}

#[test]
fn wide_math_operands() {
    let mut c = Context::new(9).unwrap();
    for n in [
        "999999999",
        "1000000000",
        "-1999999997",
        "-1999999998",
        "1.1e1000000",
    ] {
        assert_eq!(c.pow(&Decimal::ONE, &d(n)), Decimal::ONE, "{n}");
        assert_eq!(c.clear_status(), Status::EMPTY, "{n}");
    }
    for (n, want) in [
        ("1000000000", "1.03337234E+845098040"),
        ("1000000001", "7.23360635E+845098040"),
    ] {
        assert_eq!(c.pow(&d("7"), &d(n)), d(want));
        assert_eq!(c.clear_status(), Status::INEXACT | Status::ROUNDED);
    }
    assert_eq!(c.log10(&d("1e-1999998")), d("-1999998"));
    assert_eq!(c.log10(&d("1e1000000")), d("1000000"));
    assert_eq!(c.clear_status(), Status::EMPTY);

    // A representable tiny quantum is preserved, even past decNumber's input limit.
    let x = d("1e-1000000000");
    let z = c.simplified(decimal::Simplified::Quantize(&x, &x));
    assert_eq!(z, x);
    assert_eq!(z.exponent(), x.exponent());
    assert_eq!(c.status(), Status::EMPTY);
}

#[test]
fn simplified_dialect() {
    use decimal::Simplified;
    let mut c = Context::new(9).unwrap().with_rounding(Rounding::HalfUp);
    let delta = d("77e-9");
    assert_eq!(
        c.simplified(Simplified::Sub(&Decimal::ONE, &delta))
            .to_string(),
        "0.99999992"
    );
    assert_eq!(c.clear_status(), Status::ROUNDED | Status::INEXACT);
    assert_eq!(c.sub(&Decimal::ONE, &delta).to_string(), "0.999999923");
    assert_eq!(
        c.simplified(Simplified::Div(&d("2.40"), &Decimal::ONE))
            .to_string(),
        "2.4"
    );
    assert_eq!(
        c.simplified(Simplified::Pow(&Decimal::ZERO, &Decimal::ZERO)),
        Decimal::ONE
    );
    assert_eq!(
        c.simplified(Simplified::Plus(&d("1.111111111"))),
        d("1.11111111")
    );
    assert!(c.clear_status().contains(Status::LOST_DIGITS));
    assert_eq!(c.parse_simplified("-0E+6").to_string(), "0");
    assert!(c.parse_simplified("NaN").is_nan());
    assert_eq!(
        c.clear_status(),
        Status::CONVERSION_SYNTAX | Status::INVALID_OPERATION
    );
}

#[test]
fn simplified_rescale_validates_the_original_exponent() {
    use decimal::Simplified::Rescale;

    let mut c = Context::new(2).unwrap();
    let lost = Status::LOST_DIGITS | Status::INEXACT | Status::ROUNDED;
    // Rounding either input raises conditions. Even an exponent that
    // would round to an integer is invalid if originally fractional.
    for (x, y) in [("1", "1.23"), ("1.23", "1.01"), ("1.23", "1.1")] {
        let z = c.simplified(Rescale(&d(x), &d(y)));
        assert!(z.is_nan());
        assert_eq!(c.clear_status(), Status::INVALID_OPERATION | lost);
    }
    c.raise(Status::DIVISION_BY_ZERO);
    assert!(c.simplified(Rescale(&Decimal::ONE, &d("1.23"))).is_nan());
    assert_eq!(
        c.clear_status(),
        Status::DIVISION_BY_ZERO | Status::INVALID_OPERATION | lost
    );

    // An integral exponent still gets the normal subset input rounding.
    assert_eq!(c.simplified(Rescale(&d("1.23"), &d("-1.00"))), d("1.2"));
    assert_eq!(c.clear_status(), lost);

    // The published GDA subset requires operand flags even on rejection.
    let mut c = Context::new(9).unwrap();
    for (y, flags) in [
        ("2.000001", Status::EMPTY),
        ("2.00100000000", Status::ROUNDED),
        ("2.000000001", lost),
    ] {
        assert!(c.simplified(Rescale(&d("222"), &d(y))).is_nan());
        assert_eq!(c.clear_status(), flags | Status::INVALID_OPERATION);
    }
}

#[test]
fn integral_input_keeps_its_exponent_until_encoding() {
    let mut c = Context::DECIMAL64;
    for v in ["-0E+384", "1.23E+384", "1E+400"] {
        assert_eq!(c.round_to_int(&d(v)).to_string(), v);
        assert_eq!(c.integral_value(&d(v)).to_string(), v);
        assert!(c.status().is_empty());
    }
}

#[test]
fn invalid_product_precedes_fma_addend_and_div_rem_unions_flags() {
    let mut c = Context::DEFAULT;
    assert_eq!(
        c.fma(&Decimal::ZERO, &Decimal::INFINITY, &d("-NaN42"))
            .to_string(),
        "NaN"
    );
    assert_eq!(c.clear_status(), Status::INVALID_OPERATION);
    let (q, r) = c.div_rem(&Decimal::ONE, &Decimal::ZERO);
    assert!(q.is_infinite() && r.is_nan());
    assert_eq!(
        c.clear_status(),
        Status::INVALID_OPERATION | Status::DIVISION_BY_ZERO
    );
    assert!(c.rem(&Decimal::ONE, &Decimal::ZERO).is_nan());
    assert_eq!(c.clear_status(), Status::INVALID_OPERATION);
}

#[test]
fn digit_boundaries_and_binary_divisors() {
    for k in 0..=128 {
        let n = BigUint::from(1u8) << k as usize;
        for coeff in [&n - 1u8, n.clone(), &n + 1u8] {
            let v = Decimal::from(coeff.clone());
            assert_eq!(v.precision(), coeff.to_string().len());
        }
    }
    for k in [1usize, 3, 39, 95, 127] {
        let denominator = BigUint::from(1u8) << k;
        let y = Decimal::from(denominator);
        for a in ["1.00", "-17", "99999999999999999999999999999999999999999"] {
            let x = d(a);
            let mut exact = Context::UNLIMITED;
            let q = exact.div(&x, &y);
            assert_eq!(exact.mul(&q, &y), x);
            assert!(exact.status().is_empty());
            for p in [1, 7, 16, 34, 80, 128] {
                let mut c = Context::new(p).unwrap();
                let mut r = c;
                assert_eq!(c.div(&x, &y).to_string(), r.round(&q).to_string());
                assert_eq!(c.status(), r.status());
            }
        }
    }
}

#[test]
fn directed_tiny_angles_keep_the_cubic_correction() {
    let mut c = Context::new(3).unwrap().with_rounding(Rounding::Down);
    let x = d("1.00000000000000000000000000000001E-10");
    assert_eq!(c.sin(&x), d("9.99E-11"));
    assert_eq!(c.atan(&x), d("9.99E-11"));
    assert_eq!(c.atan2(&d("1E-100"), &Decimal::ONE), d("9.99E-101"));
    assert!(c.status().contains(Status::INEXACT));
}

#[test]
fn power_does_not_report_an_intermediate_clamp() {
    let mut c = Context::new(7)
        .unwrap()
        .with_exponents(-6, 7)
        .unwrap()
        .with_clamp(true);
    assert_eq!(c.pow(&d("4E+6"), &d("0.5")).to_string(), "2000.000");
    assert_eq!(c.status(), Status::INEXACT | Status::ROUNDED);
}

#[test]
fn scientific_format_outside_context_limits() {
    let x = d("1e1000000000000000000");
    assert_eq!(format!("{x:.2e}"), "1.00e1000000000000000000");
    let x = d("-9.998e1000000000000000000");
    assert_eq!(format!("{x:.2E}"), "-1.00E1000000000000000001");
    let x = d("1.235e-1000000000000000010");
    assert_eq!(format!("{x:.2e}"), "1.24e-1000000000000000010");
}

#[cfg(feature = "serde")]
#[test]
fn decimal_serde_traits() {
    fn check<T: serde::Serialize + serde::de::DeserializeOwned>() {}
    check::<Decimal>();
}

#[test]
fn trim_wide_exponent() {
    let x = d("1200E-4294967296");
    let trimmed = x.trim();
    assert_eq!(trimmed, x);
    assert_eq!(trimmed.exponent(), x.exponent() + 2);
}

#[test]
fn reduce_wide_exponent() {
    let mut c = Context::DEFAULT.with_exponents(-100, 1 << 32).unwrap();
    let x = Decimal::from(1200);
    let reduced = c.reduce(&x);
    assert_eq!(reduced, x);
    assert_eq!(reduced.exponent(), 2);
}

#[test]
fn power_wide_exponent() {
    // Put Etiny exactly 2^32 places below the exact root's exponent.
    let mut c = Context::new(3)
        .unwrap()
        .with_exponents(2 - (1 << 32), 100)
        .unwrap();
    let z = c.pow(&Decimal::from(4), &d("0.5"));
    assert_eq!(z, Decimal::from(2));
    assert_eq!(z.exponent(), -2);
}

#[test]
fn logical_width_and_validation() {
    let mut c = Context::UNLIMITED;
    assert_eq!(c.xor(&d("10101"), &d("11")), d("10110"));
    let mut c = Context::new(39).unwrap();
    let ones = d(&"1".repeat(39));
    assert_eq!(c.invert(&Decimal::ZERO), ones);
    assert_eq!(c.invert(&ones), Decimal::ZERO);
    let mut c = Context::new(40).unwrap();
    assert_eq!(c.invert(&ones), d(&format!("1{}", "0".repeat(39))));
    let large = d(&"101".repeat(20));
    assert_eq!(
        c.or(&Decimal::ZERO, &large),
        d(&format!("1{}", "101".repeat(13)))
    );
    assert_eq!(c.and(&large, &d("111")), d("101"));
    assert_eq!(c.xor(&large, &large), Decimal::ZERO);
    let mut c = Context::new(2).unwrap();
    for bad in [
        "211",
        "2e0",
        "1.0",
        "-0",
        "NaN",
        "Inf",
        &format!("2{}", "1".repeat(60)),
    ] {
        assert!(c.or(&Decimal::ONE, &d(bad)).is_nan());
        assert_eq!(c.clear_status(), Status::INVALID_OPERATION);
    }
}

#[test]
fn large_significand_separates_point_exponent_and_payload() {
    let digits = "1234567890".repeat(100);
    let value = d(&format!("-000.{digits}E+17"));
    assert_eq!(value.exponent(), -983);
    assert_eq!(value.coefficient(), digits.parse::<BigUint>().unwrap());
    let payload = format!("sNaN{digits}");
    assert_eq!(d(&payload).to_string(), payload);
    assert!(format!("{digits}x").parse::<Decimal>().is_err());
}

/// The digits are read and written in words of 19, and up to 38 of them use
/// the scanner of the bounded types.
#[test]
fn text_at_word_boundaries() {
    for n in (1..=60).chain([75, 76, 77, 94, 95, 96, 113, 114, 115, 1000]) {
        let digits: String = "9081726354".chars().cycle().take(n).collect();
        let value = digits
            .bytes()
            .fold(BigUint::ZERO, |m, b| m * 10u8 + (b - b'0'));
        for point in [0, 1, 18, 19, 20, 38, n / 2, n] {
            if point > n {
                continue;
            }
            let (whole, fraction) = digits.split_at(n - point);
            let zeros = "0".repeat(n % 23);
            for s in [
                format!("{whole}.{fraction}"),
                format!("+{zeros}{whole}.{fraction}e0"),
                format!("{digits}E-{point}"),
            ] {
                let x = d(&s);
                assert_eq!(
                    (x.coefficient(), x.exponent()),
                    (value.clone(), -(point as i64))
                );
            }
            let mut canonical = match (whole, fraction) {
                (_, "") => whole.to_string(),
                ("", _) => format!("0.{fraction}"),
                _ => format!("{whole}.{fraction}"),
            };
            let x = d(&canonical);
            assert_eq!(x.to_string(), canonical);
            assert_eq!(format!("{x:>1100}"), format!("{canonical:>1100}"));
            canonical.insert(0, '-');
            assert_eq!((-x).to_string(), canonical);
        }
        // Any other byte is rejected in every position.
        for bad in ['/', ':', ' ', '_', 'x', '\u{b2}'] {
            for at in [0, 1, n / 2, n] {
                if at <= n {
                    let mut s = digits.clone();
                    s.insert(at, bad);
                    assert!(s.parse::<Decimal>().is_err(), "{s}");
                }
            }
        }
        assert!(format!("{digits}.1.").parse::<Decimal>().is_err());
    }
}
