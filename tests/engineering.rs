//! GDA engineering notation on native interchange words.
use decimal::{Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, d32, d64, d96, d128, d256};

#[test]
fn decimal_point_and_exponent() -> Result<(), decimal::ParseError> {
    for (source, expected) in [
        ("1.23E+4", "12.3E+3"),
        ("1E+1", "10"),
        ("-1E+2", "-100"),
        ("-123.450", "-123.450"),
        ("1.00E-6", "0.00000100"),
        ("1.2E-7", "120E-9"),
        ("1E-8", "10E-9"),
        ("-0E-7", "-0.0E-6"),
        ("0E+2", "0.0E+3"),
        ("-0E+1", "-0.00E+3"),
        ("0E-9", "0E-9"),
        ("-sNaN12", "-sNaN12"),
        ("NaN42", "NaN42"),
        ("Infinity", "Infinity"),
    ] {
        macro_rules! check {
            ($($t:ty),+) => { $(
                assert_eq!(source.parse::<$t>()?.engineering().to_string(), expected);
            )+ };
        }
        check!(
            d32, d64, d96, d128, d256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
        );
    }
    let x = "1.23E+4".parse::<d64>()?;
    assert_eq!(format!("{:+012.0}", x.engineering()), "+000012.3E+3");
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn matches_decimal() {
    macro_rules! check {
        ($($t:ty),+) => { $(
            for x in [<$t>::MAX, <$t>::MIN, <$t>::MIN_POSITIVE, <$t>::MIN_POSITIVE_SUBNORMAL] {
                assert_eq!(x.engineering().to_string(), x.to_decimal().to_engineering_string());
            }
        )+ };
    }
    check!(
        d32, d64, d96, d128, d256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
    );
}
