//! Exact JSON numbers, enabled by the `serde_json` feature.
//!
//! The ordinary `serde` implementation writes a decimal as a JSON string,
//! because most JSON parsers read a number as a binary float. Use this
//! module for an API that requires numbers. `serde_json` passes
//! the text of the number through unchanged, so no digit is lost.
//!
//! ```
//! use decimal::{Decimal, Fixed64, json_number::{self, JsonNumber}};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Serialize, Deserialize)]
//! struct Order {
//!     #[serde(with = "json_number")]
//!     price: Fixed64<2>,
//!     #[serde(with = "json_number::option", default)]
//!     discount: Option<Decimal>,
//!     fills: Vec<JsonNumber<Decimal>>,
//! }
//!
//! let json = r#"{"price":19.90,"discount":null,"fills":[0.10000000000000000001]}"#;
//! let order: Order = serde_json::from_str(json)?;
//! assert_eq!(order.price.raw(), 1990);
//! assert_eq!(serde_json::to_string(&order)?, json);
//! # Ok::<(), serde_json::Error>(())
//! ```
//!
//! Reading also accepts the string form. Fixed-point types reject a number
//! that does not fit exactly, while BID and DPD types round it as their
//! parser does. NaN and infinities have no JSON number, so writing one is an
//! error.
//!
//! # Limits
//!
//! The digits are exact only when `serde_json` reads or writes the text
//! directly. A [`serde_json::Value`] holds an `f64`, so converting through
//! one can change the number first. Fields inside `#[serde(flatten)]` or
//! an untagged enum are buffered and return an error. Other text formats
//! are not supported. Binary formats use the ordinary representation.

use alloc::{
    boxed::Box,
    string::{String, ToString},
};
use core::{fmt, str::FromStr};

use ::serde_json::value::RawValue;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de, ser};

/// A decimal whose JSON form is a number. Use it for the elements of
/// a collection, where `#[serde(with = "...")]` does not apply.
#[derive(Clone, Copy, Debug, Default, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[repr(transparent)]
pub struct JsonNumber<T>(pub T);

impl<T: fmt::Display + Serialize> Serialize for JsonNumber<T> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        serialize(&self.0, s)
    }
}

impl<'de, T: Deserialize<'de> + FromStr<Err: fmt::Display>> Deserialize<'de> for JsonNumber<T> {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        deserialize(d).map(Self)
    }
}

/// Write a JSON number with the digits of [`fmt::Display`].
///
/// # Errors
///
/// Rejects NaN and infinities.
pub fn serialize<T: fmt::Display + Serialize, S: Serializer>(
    x: &T,
    s: S,
) -> Result<S::Ok, S::Error> {
    if !s.is_human_readable() {
        return x.serialize(s);
    }
    // The only decimal text outside the JSON grammar is a special value.
    RawValue::from_string(x.to_string())
        .map_err(|_| ser::Error::custom("JSON numbers must be finite"))?
        .serialize(s)
}

/// Read a JSON number or a decimal string.
///
/// # Errors
///
/// Rejects other JSON values and numbers that the type cannot parse.
pub fn deserialize<'de, T, D>(d: D) -> Result<T, D::Error>
where
    T: Deserialize<'de> + FromStr<Err: fmt::Display>,
    D: Deserializer<'de>,
{
    if d.is_human_readable() {
        parse(&Box::<RawValue>::deserialize(d)?)
    } else {
        T::deserialize(d)
    }
}

/// Parse one raw token. Only numbers start with a digit or minus sign.
fn parse<T: FromStr<Err: fmt::Display>, E: de::Error>(raw: &RawValue) -> Result<T, E> {
    let text = raw.get();
    match text.as_bytes().first() {
        Some(b'-' | b'0'..=b'9') => text.parse().map_err(E::custom),
        Some(b'"') => ::serde_json::from_str::<String>(text)
            .map_err(E::custom)?
            .parse()
            .map_err(E::custom),
        _ => Err(E::custom("expected a JSON number or a decimal string")),
    }
}

/// Use `#[serde(with = "decimal::json_number::option", default)]` for an
/// optional field. Null maps to `None`, and `default` allows
/// the field to be absent.
pub mod option {
    use super::{Deserialize, Deserializer, FromStr, JsonNumber, Serialize, Serializer, fmt};

    /// Write a JSON number or null.
    ///
    /// # Errors
    ///
    /// Rejects NaN and infinities.
    pub fn serialize<T: fmt::Display + Serialize, S: Serializer>(
        x: &Option<T>,
        s: S,
    ) -> Result<S::Ok, S::Error> {
        x.as_ref().map(JsonNumber).serialize(s)
    }

    /// Read a JSON number, a decimal string or null.
    ///
    /// # Errors
    ///
    /// Rejects other JSON values and numbers that the type cannot parse.
    pub fn deserialize<'de, T, D>(d: D) -> Result<Option<T>, D::Error>
    where
        T: Deserialize<'de> + FromStr<Err: fmt::Display>,
        D: Deserializer<'de>,
    {
        Option::<JsonNumber<T>>::deserialize(d).map(|x| x.map(|JsonNumber(x)| x))
    }
}
