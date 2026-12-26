//! Grouped text for reports and forms.

use decimal::{Bid64, ConversionError, Fixed64, Grouping, Numeric, Scaled256, d128};

type Cents = Fixed64<2>;

#[test]
fn styles() {
    for (x, comma, indian) in [
        ("0.00", "0.00", "0.00"),
        ("-12.00", "-12.00", "-12.00"),
        ("999.99", "999.99", "999.99"),
        ("-1000.00", "-1,000.00", "-1,000.00"),
        ("12345.60", "12,345.60", "12,345.60"),
        ("123456.00", "123,456.00", "1,23,456.00"),
        ("1234567.00", "1,234,567.00", "12,34,567.00"),
        (
            "-123456789012.34",
            "-123,456,789,012.34",
            "-1,23,45,67,89,012.34",
        ),
    ] {
        let value: Cents = x.parse().unwrap();
        for (style, text) in [(Grouping::COMMA, comma), (Grouping::INDIAN, indian)] {
            assert_eq!(style.display(&value).to_string(), text);
            assert_eq!(style.parse::<Cents>(text), Ok(value));
            assert_eq!(style.parse::<Cents>(x), Ok(value), "ungrouped");
        }
    }
    let x: Cents = "-1234567.80".parse().unwrap();
    for (style, text) in [
        (Grouping::PERIOD, "-1.234.567,80"),
        (Grouping::SPACE, "-1\u{202f}234\u{202f}567,80"),
        (Grouping::APOSTROPHE, "-1’234’567.80"),
        (Grouping::new('_', '.').unwrap(), "-1_234_567.80"),
    ] {
        assert_eq!(style.display(&x).to_string(), text);
        assert_eq!(style.parse::<Cents>(text), Ok(x));
    }
    for text in ["-1 234 567,80", "-1\u{a0}234\u{a0}567,8"] {
        assert_eq!(Grouping::SPACE.parse::<Cents>(text), Ok(x));
    }
    assert_eq!(Grouping::APOSTROPHE.parse::<Cents>("-1'234'567.8"), Ok(x));
    for (separator, point) in [(',', ','), ('1', '.'), (',', '-'), ('e', '.'), ('+', ',')] {
        assert_eq!(Grouping::new(separator, point), None);
    }
    // Text with these points would parse as a thousand times the value.
    for (separator, point) in [('\u{202f}', ' '), ('\u{202f}', '\u{a0}'), ('’', '\'')] {
        assert_eq!(Grouping::new(separator, point), None);
    }
    // The other way round, the separator has no other spelling.
    let style = Grouping::new(' ', '\u{202f}').unwrap();
    let text = style.display(&x).to_string();
    assert_eq!(text, "-1 234 567\u{202f}80");
    assert_eq!(style.parse::<Cents>(&text), Ok(x));
}

#[test]
fn misplaced_separators() {
    for text in [
        "",
        "-",
        ",",
        "1,23",
        "1,2345",
        "12,34.00",
        "1234,567",
        ",123",
        "1,",
        "1,,234",
        "1,234.5,6",
        "1,234,56",
        "--1,234",
        "1.234,56",
        "1,234.5.6",
        " 1,234",
        "1 234",
        "1,234x",
        "0x1,234",
    ] {
        let result = Grouping::COMMA.parse::<Cents>(text);
        assert_eq!(result, Err(ConversionError::Invalid), "{text}");
    }
    for text in ["1.23", "1,234.00", "1.234.56", "1234.56", "1,2,3", "12.34"] {
        assert!(Grouping::PERIOD.parse::<Cents>(text).is_err(), "{text}");
    }
    for text in ["123,456", "1,234,567", "1,2,345"] {
        assert!(Grouping::INDIAN.parse::<Cents>(text).is_err(), "{text}");
    }
    // Errors from the type itself are unchanged.
    let result = Grouping::COMMA.parse::<Cents>("1,234.567");
    assert_eq!(result, Err(ConversionError::Inexact));
}

#[test]
fn format_options() {
    let x = Cents::from_raw(123_456_789);
    let grouped = Grouping::COMMA.display(&x);
    assert_eq!(format!("{grouped:+.1}"), "+1,234,567.9");
    assert_eq!(format!("{grouped:>14}"), "  1,234,567.89");
    assert_eq!(format!("{grouped:*<14}"), "1,234,567.89**");
    assert_eq!(format!("{grouped:*^15}"), "*1,234,567.89**");
    assert_eq!(format!("{grouped:3}"), "1,234,567.89");
    // Rounding can add a digit and a group.
    let x = Cents::from_raw(99_999_999);
    assert_eq!(format!("{:.1}", Grouping::COMMA.display(&x)), "1,000,000.0");
}

#[test]
fn exponents_and_special_values() {
    let style = Grouping::PERIOD;
    let x: d128 = "1.5E+7".parse().unwrap();
    assert_eq!(style.display(&x).to_string(), "1,5E+7");
    assert_eq!(format!("{:.2}", style.display(&x)), "15.000.000,00");
    assert_eq!(style.parse::<d128>("1,5E+7").unwrap(), x);
    for text in ["NaN", "-NaN12345", "Infinity", "-Infinity"] {
        let x: Bid64 = text.parse().unwrap();
        assert_eq!(style.display(&x).to_string(), text);
        assert_eq!(style.parse::<Bid64>(text).unwrap().to_string(), text);
    }
    let x = Numeric::<76, 0>::from_raw(Scaled256::from_i128(i128::MAX, 0).raw()).unwrap();
    let text = "170,141,183,460,469,231,731,687,303,715,884,105,727";
    assert_eq!(Grouping::COMMA.display(&x).to_string(), text);
    assert_eq!(Grouping::COMMA.parse(text), Ok(x));
}

#[cfg(feature = "alloc")]
#[test]
fn long_values() {
    use decimal::Decimal;

    let digits = "123".repeat(100);
    let x: Decimal = digits.parse().unwrap();
    let text = Grouping::COMMA.display(&x).to_string();
    assert_eq!(text.len(), 399);
    assert_eq!(text.replace(',', ""), digits);
    assert_eq!(Grouping::COMMA.parse::<Decimal>(&text).unwrap(), x);
}
