//! `Type`, `Encode` and `Decode` for PostgreSQL NUMERIC, including arrays.
//! Neither direction rounds.

use ::sqlx::{
    Decode, Encode, Postgres, Type,
    encode::IsNull,
    error::BoxDynError,
    postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo, PgValueFormat, PgValueRef},
};

use crate::{Decimal, PostgresNumeric};

/// Declare the column type of one decimal type.
macro_rules! column {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?) => {
        impl$(<$(const $s: i16),+>)? Type<Postgres> for crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn type_info() -> PgTypeInfo {
                PgTypeInfo::with_name("NUMERIC")
            }
        }

        impl$(<$(const $s: i16),+>)? PgHasArrayType for crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn array_type_info() -> PgTypeInfo {
                PgTypeInfo::array_of("NUMERIC")
            }
        }
    };
}

/// Parameters are always binary. Rows are text only for unprepared queries.
macro_rules! numeric {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        column!($t $(<$($s),+>)? $(where $prec)?);

        impl<$($(const $s: i16),+)?> Encode<'_, Postgres> for crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn encode_by_ref(&self, out: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
                out.extend_from_slice(self.write_pg_numeric(&mut [0; 48])?);
                Ok(IsNull::No)
            }
        }

        impl<$($(const $s: i16),+)?> Decode<'_, Postgres> for crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
                Ok(match value.format() {
                    PgValueFormat::Binary => Self::from_pg_numeric(value.as_bytes()?)?,
                    PgValueFormat::Text => Self::parse_exact(value.as_str()?)?,
                })
            }
        }
    };
}
crate::traits::decompose::formats!(numeric);

column!(Decimal);

impl Encode<'_, Postgres> for Decimal {
    fn encode_by_ref(&self, out: &mut PgArgumentBuffer) -> Result<IsNull, BoxDynError> {
        out.extend_from_slice(&self.to_pg_numeric()?);
        Ok(IsNull::No)
    }
}

impl Decode<'_, Postgres> for Decimal {
    fn decode(value: PgValueRef<'_>) -> Result<Self, BoxDynError> {
        Ok(match value.format() {
            PgValueFormat::Binary => Self::from_pg_numeric(value.as_bytes()?)?,
            PgValueFormat::Text => value.as_str()?.parse()?,
        })
    }
}
