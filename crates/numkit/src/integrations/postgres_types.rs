//! `ToSql` and `FromSql` for NUMERIC columns, used by the `postgres` and
//! `tokio-postgres` drivers. Neither direction rounds.

use std::error::Error;

use ::postgres_types::{FromSql, IsNull, ToSql, Type, to_sql_checked};
use bytes::BytesMut;

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, Decimal, DotNetDecimal, Dpd32, Dpd64, Dpd96,
    Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, NumericPrecision,
    PostgresNumeric, Scaled96, Scaled128, Scaled256,
};

/// Implement the driver traits on top of [`PostgresNumeric`].
macro_rules! numeric {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?) => {
        impl$(<$(const $s: i16),+>)? ToSql for $t$(<$($s),+>)? $(where (): NumericPrecision<$prec>)? {
            fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
                out.extend_from_slice(self.write_pg_numeric(&mut [0; 48])?);
                Ok(IsNull::No)
            }

            fn accepts(ty: &Type) -> bool {
                *ty == Type::NUMERIC
            }

            to_sql_checked!();
        }

        impl<'a $($(, const $s: i16)+)?> FromSql<'a> for $t$(<$($s),+>)? $(where (): NumericPrecision<$prec>)? {
            fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Sync + Send>> {
                Ok(Self::from_pg_numeric(raw)?)
            }

            fn accepts(ty: &Type) -> bool {
                *ty == Type::NUMERIC
            }
        }
    };
}

numeric!(Bid32);
numeric!(Bid64);
numeric!(Bid96);
numeric!(Bid128);
numeric!(Bid256);
numeric!(Dpd32);
numeric!(Dpd64);
numeric!(Dpd96);
numeric!(Dpd128);
numeric!(Dpd256);
numeric!(Fixed32<S>);
numeric!(Fixed64<S>);
numeric!(Fixed96<S>);
numeric!(Fixed128<S>);
numeric!(Fixed256<S>);
numeric!(Numeric<P, S> where P);
numeric!(Scaled96);
numeric!(Scaled128);
numeric!(Scaled256);
numeric!(Compact64);
numeric!(DotNetDecimal);

impl ToSql for Decimal {
    fn to_sql(&self, _: &Type, out: &mut BytesMut) -> Result<IsNull, Box<dyn Error + Sync + Send>> {
        out.extend_from_slice(&self.to_pg_numeric()?);
        Ok(IsNull::No)
    }

    fn accepts(ty: &Type) -> bool {
        *ty == Type::NUMERIC
    }

    to_sql_checked!();
}

impl<'a> FromSql<'a> for Decimal {
    fn from_sql(_: &Type, raw: &'a [u8]) -> Result<Self, Box<dyn Error + Sync + Send>> {
        Ok(Self::from_pg_numeric(raw)?)
    }

    fn accepts(ty: &Type) -> bool {
        *ty == Type::NUMERIC
    }
}
