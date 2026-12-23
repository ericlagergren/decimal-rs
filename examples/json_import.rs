//! Prepare a nullable JSON field for a NUMERIC(20, 2) column without rounding its value.
use std::error::Error;

use decimal::{Context, ConversionError, Decimal, Status};

fn amount(field: &[u8]) -> Result<Option<String>, Box<dyn Error>> {
    // Read the original token before a JSON decoder can convert it to f64.
    let Some(value) = Decimal::from_json(field)? else {
        return Ok(None);
    };
    if !value.is_finite() {
        return Err(ConversionError::NonFinite.into());
    }

    // A fresh context keeps one row's flags from affecting the next.
    // Discarding trailing zeros is fine. Reject any change in value.
    let mut ctx = Context::new(20)?;
    ctx.traps = Status::INVALID_OPERATION | Status::INEXACT;
    let cents = ctx.quantize(&value, 2);
    ctx.check()?;
    Ok(Some(cents.postgres_text(None)?))
}

fn main() -> Result<(), Box<dyn Error>> {
    for (field, expected) in [
        ("9007199254740993.01", Some("9007199254740993.01")),
        (r#""12.340""#, Some("12.34")),
        ("null", None),
    ] {
        let text = amount(field.as_bytes())?;
        println!("{field} -> {}", text.as_deref().unwrap_or("NULL"));
        assert_eq!(text.as_deref(), expected);
    }
    assert!(amount(b"12.345").is_err());
    assert!(amount(b"1000000000000000000.00").is_err());
    assert!(amount(br#""NaN""#).is_err());
    Ok(())
}
