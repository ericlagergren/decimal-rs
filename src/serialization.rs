//! String serialization preserves the quantum and NaN diagnostics.

use core::{fmt, marker::PhantomData, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128,
    Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96, Scaled128, Scaled256,
};

/// Parse directly from the deserializer's buffer, even without an allocator.
#[derive(Debug)]
struct DecimalVisitor<T>(PhantomData<T>);

impl<'de, T: FromStr> de::Visitor<'de> for DecimalVisitor<T>
where
    T::Err: fmt::Display,
{
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a decimal string")
    }

    fn visit_str<E: de::Error>(self, s: &str) -> Result<T, E> {
        s.parse().map_err(E::custom)
    }
}

/// Use the same text representation for every numeric format.
macro_rules! decimal_string {
    ($ty:ident $(<$($s:ident),+>)? $(where $prec:ident)?) => {
        impl$(<$(const $s: i16),+>)? Serialize for $ty$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn serialize<T: Serializer>(&self, s: T) -> Result<T::Ok, T::Error> {
                s.collect_str(self)
            }
        }

        impl<'de $( $(, const $s: i16)+ )?> Deserialize<'de> for $ty$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                d.deserialize_str(DecimalVisitor(PhantomData))
            }
        }
    };
}

decimal_string!(Bid32);
decimal_string!(Bid64);
decimal_string!(Bid96);
decimal_string!(Bid128);
decimal_string!(Dpd32);
decimal_string!(Dpd64);
decimal_string!(Dpd96);
decimal_string!(Dpd128);
decimal_string!(Fixed32<S>);
decimal_string!(Scaled96);
decimal_string!(Scaled128);
decimal_string!(Compact64);
decimal_string!(Scaled256);
decimal_string!(Fixed64<S>);
decimal_string!(Fixed96<S>);
decimal_string!(Fixed128<S>);
decimal_string!(Fixed256<S>);
decimal_string!(Numeric<P,S> where P);
decimal_string!(DotNetDecimal);
#[cfg(feature = "alloc")]
use crate::Decimal;
#[cfg(feature = "alloc")]
decimal_string!(Decimal);

/// Use `#[serde(deserialize_with = "decimal::deserialize_exact")]` on
/// a BID or DPD field to reject loss of numerical precision. The default
/// string deserializer continues to round to nearest, ties to even.
///
/// # Errors
///
/// Rejects malformed strings, overflow and inexact results.
pub fn deserialize_exact<'de, D: Deserializer<'de>, T: crate::DecimalInterchange>(
    d: D,
) -> Result<T, D::Error> {
    /// Borrow the input from the deserializer for the duration of parsing.
    struct Exact<T>(PhantomData<T>);

    impl<'de, T: crate::DecimalInterchange> de::Visitor<'de> for Exact<T> {
        type Value = T;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an exactly representable decimal string")
        }

        fn visit_str<E: de::Error>(self, s: &str) -> Result<T, E> {
            T::parse_exact(s).map_err(E::custom)
        }
    }
    d.deserialize_str(Exact(PhantomData))
}

decimal_string!(Bid256);
decimal_string!(Dpd256);
