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
//! one can change the number first. Serde does the same to fields inside
//! `#[serde(flatten)]` or an untagged enum. Strings and integers are still
//! exact there, but a number with a fraction or exponent is an error. Use
//! [`shortest`] to accept it. `serde_json` also reads an object whose first
//! key is `$serde_json::private::RawValue` into a `Value` as the JSON text
//! that it holds, so a number can arrive in that form. Other text formats are not supported. Binary
//! formats use the ordinary representation.

use alloc::string::{String, ToString};
use core::{fmt, marker::PhantomData, str::FromStr};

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
        d.deserialize_newtype_struct(TOKEN, Number::<T, false>::STREAMED)
    } else {
        T::deserialize(d)
    }
}

/// Name that makes `serde_json` pass the text of a value through, as it does
/// for [`RawValue`]. Every other deserializer ignores it. The name is not
/// documented, so the tests also cover numbers that need the raw text.
const TOKEN: &str = "$serde_json::private::RawValue";

/// Accepts raw text from `serde_json` and buffered values from untagged
/// enums and flattened fields.
///
/// `SHORTEST` also accepts a buffered float.
struct Number<T, const SHORTEST: bool> {
    /// Whether the value comes from a buffer. A map there is an object in
    /// the input, not raw text, even if it has the right key.
    buffered: bool,
    /// Result of the conversion.
    value: PhantomData<T>,
}

impl<T, const SHORTEST: bool> Number<T, SHORTEST> {
    /// Visitor for the original deserializer.
    const STREAMED: Self = Self {
        buffered: false,
        value: PhantomData,
    };
}

impl<'de, T: FromStr<Err: fmt::Display>, const SHORTEST: bool> de::Visitor<'de>
    for Number<T, SHORTEST>
{
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON number or a decimal string")
    }

    fn visit_map<A: de::MapAccess<'de>>(self, mut map: A) -> Result<T, A::Error> {
        if self.buffered || map.next_key::<String>()?.as_deref() != Some(TOKEN) {
            return Err(de::Error::invalid_type(de::Unexpected::Map, &self));
        }
        let raw = map.next_value::<String>()?;
        if map.next_key::<de::IgnoredAny>()?.is_some() {
            return Err(de::Error::invalid_type(de::Unexpected::Map, &self));
        }
        // Only numbers start with a digit or minus sign.
        match raw.as_bytes().first() {
            Some(b'-' | b'0'..=b'9') => self.visit_str(&raw),
            Some(b'"') => {
                let text = ::serde_json::from_str::<String>(&raw).map_err(de::Error::custom)?;
                self.visit_str(&text)
            }
            _ => Err(de::Error::custom(
                "expected a JSON number or a decimal string",
            )),
        }
    }

    fn visit_newtype_struct<D: Deserializer<'de>>(self, d: D) -> Result<T, D::Error> {
        d.deserialize_any(Self {
            buffered: true,
            ..self
        })
    }

    fn visit_str<E: de::Error>(self, s: &str) -> Result<T, E> {
        s.parse().map_err(E::custom)
    }

    fn visit_i64<E: de::Error>(self, n: i64) -> Result<T, E> {
        self.visit_str(&n.to_string())
    }

    fn visit_u64<E: de::Error>(self, n: u64) -> Result<T, E> {
        self.visit_str(&n.to_string())
    }

    fn visit_f64<E: de::Error>(self, n: f64) -> Result<T, E> {
        if SHORTEST {
            return self.visit_str(&n.to_string());
        }
        Err(E::custom(
            "this number was buffered as a binary float, so its digits are lost",
        ))
    }
}

/// Read numbers inside untagged enums and flattened fields, where serde has
/// already converted them to `f64`. The result has the shortest digits that
/// give the same `f64`, which are the original digits if there were at most
/// 15. Longer numbers can change without an error. Output is the same as
/// [`json_number`](self).
pub mod shortest {
    pub use super::serialize;
    use super::{Deserialize, Deserializer, FromStr, Number, TOKEN, fmt};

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
            d.deserialize_newtype_struct(TOKEN, Number::<T, true>::STREAMED)
        } else {
            T::deserialize(d)
        }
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
