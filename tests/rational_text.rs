//! Exact decimal conversion, repeating cycles and explicit work limits.
#![cfg(feature = "alloc")]

use numkit::{
    BigInt, BigUint,
    ConversionError::{self, Invalid, Range},
    MAX_PRECISION, Rational as R,
};

#[test]
fn accepted() -> Result<(), ConversionError> {
    for (text, n, d, canonical) in [
        ("-0", 0, 1, "0"),
        ("-.0(0)", 0, 1, "0"),
        ("+00123.", 123, 1, "123"),
        ("1.25e-3", 1, 800, "0.00125"),
        ("-002e+3", -2000, 1, "-2000"),
        ("+.005E+02", 1, 2, "0.5"),
        ("0.(9)", 1, 1, "1"),
        (".(3)", 1, 3, "0.(3)"),
        ("-0.1(6)", -1, 6, "-0.1(6)"),
        ("-9.9(9)", -10, 1, "-10"),
        ("3.(142857)", 22, 7, "3.(142857)"),
        ("2.4(428571)", 171, 70, "2.4(428571)"),
        ("0.(003003)", 1, 333, "0.(003)"),
        ("1.20(0)", 6, 5, "1.2"),
        ("0.1(6)e+2", 50, 3, "16.(6)"),
        ("1.(6)E-1", 1, 6, "0.1(6)"),
    ] {
        let x = R::parse_decimal(text)?;
        assert_eq!(x, R::new(n, d)?, "{text}");
        let budget = canonical.bytes().filter(u8::is_ascii_digit).count();
        assert_eq!(x.to_repeating_decimal(budget)?, canonical);
        assert_eq!(x.to_repeating_decimal(budget - 1), Err(Range));
    }
    // Keep the existing Display / FromStr grammar independent.
    assert!("0.(3)".parse::<R>().is_err());
    assert!("0.5".parse::<R>().is_err());
    assert_eq!(R::new(1, 3)?.to_string(), "1/3");
    Ok(())
}

#[test]
fn malformed() {
    for s in [
        "",
        "+",
        "-",
        ".",
        "+.",
        " 1",
        "1 ",
        "..1",
        "1e",
        "1e+",
        "1ee2",
        "1e2e3",
        "1e--2",
        "e7",
        ".e0",
        "NaN",
        "-Infinity",
        "1/3",
        "-+1",
        "1_000",
        "３",
        "1(3)",
        "3.()",
        "0.(",
        "0.3)",
        "1.2((3))",
        "1.(1)(2)",
        "1.(2)3",
        "1.(-3)",
        "1.(e3)",
        "1.(2)e+",
        "1.(1.2)",
    ] {
        assert_eq!(R::parse_decimal(s), Err(Invalid), "{s}");
    }
}

#[test]
fn limits() -> Result<(), ConversionError> {
    for s in [
        "1e10000000",
        "0e-10000001",
        "1e2147483647",
        "1e-2147483648",
        "1e+2147483648",
        "-1.2(3)E-123456789123456789123456789",
    ] {
        assert_eq!(
            R::parse_decimal_with_limit(s, usize::MAX),
            Err(Range),
            "{s}"
        );
    }
    let too_long = "0".repeat(MAX_PRECISION + 7);
    assert_eq!(R::parse_decimal(&too_long), Err(Range));
    assert_eq!(R::parse_decimal_with_limit("0", 0), Err(Range));
    assert_eq!(R::parse_decimal_with_limit("0.1(6)", 2), Err(Range));
    assert_eq!(R::parse_decimal_with_limit("1e0000", 4), Err(Range));
    assert_eq!(R::parse_decimal_with_limit("1e-3", 3), Err(Range));
    assert_eq!(R::parse_decimal_with_limit("1e-3", 4)?, R::new(1, 1000)?);
    let huge = R::from_ratio(BigInt::from(1) << 8192usize, BigUint::from(3u8))?;
    assert_eq!(huge.to_repeating_decimal(8), Err(Range));
    Ok(())
}

#[test]
fn digit_streams() -> Result<(), ConversionError> {
    assert_eq!(R::ONE.decimal_digits().next(), None);
    assert!(R::new(-13, 8)?.decimal_digits().eq([6, 2, 5]));
    assert!(
        R::new(1, 333)?
            .decimal_digits()
            .take(6)
            .eq([0, 0, 3, 0, 0, 3])
    );
    let x = R::new(1, 100019)?;
    assert_eq!(x.to_repeating_decimal(500), Err(Range));
    let mut remainder = 1u32;
    let mut digits = x.decimal_digits();
    for _ in 0..2048 {
        remainder *= 10;
        assert_eq!(digits.next(), Some((remainder / 100019) as u8));
        remainder %= 100019;
    }
    let x = R::parse_decimal("1e-200")?;
    assert_eq!(x.decimal_digits().count(), 200);
    assert_eq!(x.to_repeating_decimal(200), Err(Range));
    assert_eq!(
        x.to_repeating_decimal(201)?,
        format!("0.{}1", "0".repeat(199))
    );
    Ok(())
}

#[test]
fn exact_round_trips() -> Result<(), ConversionError> {
    for n in -20..=20 {
        for d in 1..=80 {
            let x = R::new(n, d)?;
            let s = x.to_repeating_decimal(84)?;
            assert_eq!(R::parse_decimal(&s)?, x, "{n}/{d} became {s}");
        }
    }
    let long = format!("-{}.001({})", "9".repeat(140), "0".repeat(199) + "7");
    let x = R::parse_decimal(&long)?;
    assert_eq!(x.to_repeating_decimal(343)?, long);
    Ok(())
}

/// Digits are read in groups of 19 and joined in halves. This used to take
/// quadratic time, 16 seconds for four million digits in a release build.
#[test]
fn long_operands() -> Result<(), ConversionError> {
    // 10^k - 1 is all nines, and zeros at either end move the groups. Try the
    // lengths around one and two groups, and around the 32 groups or 608
    // digits below which the conversion does not split further.
    for k in [1, 18, 19, 20, 38, 39, 607, 608, 609, 1217, 5000] {
        let n = BigUint::from(10u8).pow(k as u32) - 1u8;
        let nines = "9".repeat(k);
        for text in [nines.clone(), format!("-000{nines}"), format!("+{nines}/1")] {
            let sign = if text.starts_with('-') { -1 } else { 1 };
            let want = R::from_ratio(BigInt::from(n.clone()) * sign, BigUint::from(1u8))?;
            assert_eq!(text.parse::<R>()?, want, "{k}");
        }
        let small = R::from_ratio(BigInt::from(n.clone()), &n + 1u8)?;
        assert_eq!(R::parse_decimal(&format!("0.{nines}"))?, small, "{k}");
        assert_eq!(R::parse_decimal(&format!("0.({nines})"))?, R::ONE, "{k}");
        assert_eq!(format!("{nines}/1{}", "0".repeat(k)).parse::<R>()?, small);
    }
    // Long enough to take seconds in a debug build if the time is quadratic.
    let long = "7".repeat(300_000);
    assert!(long.parse::<R>()?.is_integer());
    Ok(())
}
