//! JSON numbers keep every digit and never become a binary float.

use decimal::{
    Bid64, Decimal, Dpd128, Fixed64, Numeric, Scaled128,
    json_number::{self, JsonNumber},
};
use serde::{Deserialize, Serialize};

fn read<T>(json: &str) -> Option<String>
where
    T: for<'a> Deserialize<'a> + core::str::FromStr<Err: core::fmt::Display> + ToString,
{
    let from_str = serde_json::from_str::<JsonNumber<T>>(json).ok();
    let from_reader = serde_json::from_reader::<_, JsonNumber<T>>(json.as_bytes()).ok();
    let text = from_str.map(|x| x.0.to_string());
    assert_eq!(text, from_reader.map(|x| x.0.to_string()));
    text
}

#[test]
fn exact_digits() {
    // Every one of these changes when it passes through f64.
    for s in [
        "0.10000000000000000000000000000000000001",
        "123456789012345678901234567890.00",
        "-0.00",
        "1E+400",
        "1.50E-400",
        "9007199254740993",
    ] {
        assert_eq!(read::<Decimal>(s).as_deref(), Some(s));
        let x: Decimal = s.parse().unwrap();
        assert_eq!(serde_json::to_string(&JsonNumber(x)).unwrap(), s);
    }
    assert_eq!(read::<Dpd128>("-1.10").as_deref(), Some("-1.10"));
    assert_eq!(read::<Scaled128>(" 1.10 ").as_deref(), Some("1.10"));
    assert_eq!(read::<Numeric<4, 2>>("12.3").as_deref(), Some("12.30"));
}

#[test]
fn strings_and_rejections() {
    type Cents = Fixed64<2>;
    assert_eq!(read::<Cents>(r#""1.25""#).as_deref(), Some("1.25"));
    assert_eq!(read::<Cents>(r#""\u0031.25""#).as_deref(), Some("1.25"));
    assert_eq!(read::<Bid64>(r#""NaN""#).as_deref(), Some("NaN"));
    for bad in [
        "1.255", "1e30", "null", "true", "[1]", "{}", "NaN", "+1", ".5", "01", r#""x""#, "",
    ] {
        assert_eq!(read::<Cents>(bad), None, "{bad}");
    }
    // The same rounding as the string form.
    assert_eq!(
        read::<Bid64>("0.12345678901234565").as_deref(),
        Some("0.1234567890123456")
    );
    for x in [
        Bid64::NAN,
        Bid64::SNAN,
        Bid64::INFINITY,
        Bid64::NEG_INFINITY,
    ] {
        assert!(serde_json::to_string(&JsonNumber(x)).is_err());
    }
}

#[derive(Debug, Deserialize, PartialEq, Serialize)]
struct Row {
    #[serde(with = "json_number")]
    a: Fixed64<2>,
    #[serde(with = "json_number::option", default)]
    b: Option<Fixed64<2>>,
    c: Vec<Option<JsonNumber<Fixed64<2>>>>,
}

#[test]
fn fields() {
    let json = r#"{"a":0.10,"b":2.00,"c":[-3.25,null]}"#;
    let row: Row = serde_json::from_str(json).unwrap();
    assert_eq!(row.b, Some(Fixed64::from_raw(200)));
    assert_eq!(serde_json::to_string(&row).unwrap(), json);
    let pretty = serde_json::to_string_pretty(&row).unwrap();
    assert_eq!(serde_json::from_str::<Row>(&pretty).unwrap(), row);
    for json in [r#"{"a":1,"c":[]}"#, r#"{"a":1,"b":null,"c":[]}"#] {
        assert_eq!(serde_json::from_str::<Row>(json).unwrap().b, None);
    }

    // Binary formats keep the ordinary representation.
    let bytes = postcard::to_allocvec(&row).unwrap();
    assert_eq!(postcard::from_bytes::<Row>(&bytes).unwrap(), row);
    let x = Fixed64::<2>::from_raw(125);
    assert_eq!(
        postcard::to_allocvec(&JsonNumber(x)).unwrap(),
        postcard::to_allocvec(&x).unwrap()
    );
}

/// Buffered fields would otherwise pass through a float.
#[test]
fn buffered_fields_fail() {
    #[derive(Debug, Deserialize)]
    #[expect(dead_code, reason = "only the error is of interest")]
    struct Outer {
        #[serde(flatten)]
        row: Row,
    }
    let json = r#"{"a":0.10,"c":[]}"#;
    assert!(serde_json::from_str::<Outer>(json).is_err());
}

/// Strings and integers survive the buffer of an untagged enum.
#[test]
fn untagged_enums() {
    #[derive(Debug, Deserialize)]
    #[serde(untagged)]
    enum Strict {
        Price {
            #[serde(with = "json_number")]
            price: Decimal,
        },
    }
    #[derive(Debug, Deserialize)]
    #[serde(untagged)]
    enum Shortest {
        Price {
            #[serde(with = "json_number::shortest")]
            price: Decimal,
        },
    }
    let strict = |s: &str| {
        let json = format!(r#"{{"price":{s}}}"#);
        let row = serde_json::from_str(&json).ok();
        row.map(|Strict::Price { price }| price.to_string())
    };
    let shortest = |s: &str| {
        let json = format!(r#"{{"price":{s}}}"#);
        let row = serde_json::from_str(&json).ok();
        row.map(|Shortest::Price { price }| price.to_string())
    };
    for f in [&strict as &dyn Fn(&str) -> Option<String>, &shortest] {
        assert_eq!(
            f(r#""0.10000000000000000001""#).as_deref(),
            Some("0.10000000000000000001")
        );
        assert_eq!(
            f("18446744073709551615").as_deref(),
            Some("18446744073709551615")
        );
        assert_eq!(f("-50000").as_deref(), Some("-50000"));
        assert_eq!(f("true"), None);
        assert_eq!(f("{}"), None);
    }
    assert_eq!(strict("0.05"), None);
    assert_eq!(shortest("0.05").as_deref(), Some("0.05"));
}

/// The key that `serde_json` uses internally is not a number in the input.
#[test]
fn objects_are_not_numbers() {
    #[derive(Debug, Deserialize)]
    #[expect(dead_code, reason = "only the error is of interest")]
    struct Outer {
        #[serde(flatten)]
        row: Row,
    }
    #[derive(Debug, Deserialize)]
    #[serde(untagged)]
    #[expect(dead_code, reason = "only the error is of interest")]
    enum Untagged {
        Strict(JsonNumber<Decimal>),
        Shortest(#[serde(with = "json_number::shortest")] Decimal),
    }
    for object in [
        r#"{"$serde_json::private::RawValue":"1.25"}"#,
        r#"{"$serde_json::private::RawValue":"\"1.25\""}"#,
        r#"{"$serde_json::private::RawValue":"1.25","extra":1}"#,
    ] {
        assert_eq!(read::<Decimal>(object), None, "{object}");
        assert!(
            serde_json::from_str::<Untagged>(object).is_err(),
            "{object}"
        );
        let row = format!(r#"{{"a":{object},"c":[]}}"#);
        assert!(serde_json::from_str::<Row>(&row).is_err(), "{object}");
        assert!(serde_json::from_str::<Outer>(&row).is_err(), "{object}");
    }
    // The text itself still arrives through a buffered number or string.
    assert!(serde_json::from_str::<Untagged>(r#""1.25""#).is_ok());
    let value = serde_json::json!("1.25");
    assert!(serde_json::from_value::<JsonNumber<Decimal>>(value).is_ok());
}
