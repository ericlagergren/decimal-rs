//! Read and write decimal fields as unquoted JSON numbers with `serde_json`.
//!
//! Ordinary `serde` output quotes a decimal. Use `#[serde(with = "numkit::json_number")]`
//! where a schema requires a number, [`option`] for nullable fields and
//! [`JsonNumber`] for collection elements. The `serde_json` feature enables
//! both `serde` and `alloc`.
//!
//! ```
//! use numkit::{Decimal, Fixed64, json_number::JsonNumber};
//! use serde::{Deserialize, Serialize};
//!
//! #[derive(Deserialize, Serialize)]
//! struct Invoice {
//!     #[serde(with = "numkit::json_number")]
//!     total: Fixed64<2>,
//!     #[serde(default, with = "numkit::json_number::option")]
//!     tax: Option<Decimal>,
//!     rates: Vec<JsonNumber<Decimal>>,
//! }
//!
//! let text = r#"{"total":"3.70","rates":[0.10000000000000000001]}"#;
//! let invoice: Invoice = serde_json::from_str(text)?;
//! assert_eq!(invoice.total.raw(), 370);
//! assert_eq!(serde_json::to_string(&invoice)?,
//!            r#"{"total":3.70,"tax":null,"rates":[0.10000000000000000001]}"#);
//! # Ok::<(), serde_json::Error>(())
//! ```
//!
//! # When do digits survive?
//!
//! Deserialize directly from JSON text or bytes. The destination parser
//! receives the original digits of a number or decimal string. Fixed point
//! requires an exact fit. BID and DPD may round. Output uses `Display` and
//! rejects NaN and infinity. Binary formats use ordinary Serde encoding.
//!
//! Passing through [`serde_json::Value`], a flattened field or an untagged
//! enum can turn a fraction into an `f64` before this adapter sees it.
//! Buffered strings and integers still work. Buffered floats are rejected
//! unless you opt into [`shortest`]. Also avoid `Value` when validating input
//! shape, since `serde_json` can interpret an object starting with the private
//! `$serde_json::private::RawValue` key as the JSON text it contains.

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

/// Accept a buffered binary float using its shortest round-trip decimal.
///
/// Use `#[serde(with = "numkit::json_number::shortest")]` only when
/// losing input precision and trailing zeros is acceptable. Different
/// input numbers can produce the same `f64`. Direct JSON input and output
/// follow the [ordinary adapter](crate::json_number).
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

/// Map a nullable JSON number to `Option<T>`.
///
/// Add `#[serde(default, with = "numkit::json_number::option")]` to
/// accept both a missing field and explicit `null` as `None`. Serialization
/// writes `None` as `null` unless the field is skipped.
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
