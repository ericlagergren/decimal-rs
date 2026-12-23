//! String serialization preserves the quantum and NaN diagnostics.

use core::{fmt, marker::PhantomData, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::{Bid32, Bid64, Bid128, Dpd32, Dpd64, Dpd128, ParseError};

/// Parse directly from the deserializer's buffer, even without an allocator.
#[derive(Debug)]
struct DecimalVisitor<T>(PhantomData<T>);

impl<'de, T: FromStr<Err = ParseError>> de::Visitor<'de> for DecimalVisitor<T> {
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a decimal string")
    }

    fn visit_str<E: de::Error>(self, s: &str) -> Result<T, E> {
        s.parse().map_err(E::custom)
    }
}

/// Use the same text representation for every floating-point format.
macro_rules! decimal_string {
    ($ty:ty) => {
        impl Serialize for $ty {
            fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                s.collect_str(self)
            }
        }

        impl<'de> Deserialize<'de> for $ty {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                d.deserialize_str(DecimalVisitor(PhantomData))
            }
        }
    };
}

decimal_string!(Bid32);
decimal_string!(Bid64);
decimal_string!(Bid128);
decimal_string!(Dpd32);
decimal_string!(Dpd64);
decimal_string!(Dpd128);
#[cfg(feature = "alloc")]
decimal_string!(crate::Decimal);
