//! `ToSql` and `FromSql` for `Numeric` columns on the PostgreSQL backend.
//! Neither direction rounds. The expression traits are derived on the types.

use std::io::Write;

use ::diesel::{
    deserialize::{self, FromSql},
    pg::{Pg, PgValue},
    serialize::{self, IsNull, Output, ToSql},
    sql_types::Numeric,
};

use crate::{Decimal, PostgresNumeric};

/// Pass the unchanged field to the shared codec.
macro_rules! numeric {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s: i16),+>)? ToSql<Numeric, Pg> for crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
                out.write_all(self.write_pg_numeric(&mut [0; 48])?)?;
                Ok(IsNull::No)
            }
        }

        impl$(<$(const $s: i16),+>)? FromSql<Numeric, Pg> for crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn from_sql(value: PgValue<'_>) -> deserialize::Result<Self> {
                Ok(Self::from_pg_numeric(value.as_bytes())?)
            }
        }
    };
}
crate::traits::decompose::formats!(numeric);

impl ToSql<Numeric, Pg> for Decimal {
    fn to_sql<'b>(&'b self, out: &mut Output<'b, '_, Pg>) -> serialize::Result {
        out.write_all(&self.to_pg_numeric()?)?;
        Ok(IsNull::No)
    }
}

impl FromSql<Numeric, Pg> for Decimal {
    fn from_sql(value: PgValue<'_>) -> deserialize::Result<Self> {
        Ok(Self::from_pg_numeric(value.as_bytes())?)
    }
}
