//! Parameters carry the unchanged NUMERIC field. Reading a row needs a server.
#![cfg(test)]

use numkit::{Bid64, Decimal, Fixed64, Numeric, Scaled128};
use sqlx::{
    Decode, Encode, Postgres, Type, TypeInfo,
    postgres::{PgArgumentBuffer, PgHasArrayType, PgTypeInfo},
};

fn check<T>(x: &T, field: &[u8])
where
    T: PgHasArrayType
        + Type<Postgres>
        + for<'a> Encode<'a, Postgres>
        + for<'a> Decode<'a, Postgres>,
{
    let mut out = PgArgumentBuffer::default();
    assert!(!x.encode_by_ref(&mut out).unwrap().is_null());
    assert_eq!(out.as_slice(), field);
    assert_eq!(T::type_info().name(), "NUMERIC");
    assert!(!T::compatible(&<f64 as Type<Postgres>>::type_info()));
    // The server reports `_numeric`, which matches only by element type.
    let array = <Vec<T> as Type<Postgres>>::type_info();
    assert!(array.type_eq(&PgTypeInfo::array_of("NUMERIC")));
}

#[test]
fn numeric_parameters() {
    let field = [0, 2, 0, 0, 0x40, 0, 0, 2, 0, 12, 0x0d, 0x48];
    check(&Fixed64::<2>::from_raw(-1234), &field);
    check(&Numeric::<4, 2>::from_i128(-1234).unwrap(), &field);
    check(&Scaled128::new(-1234, 2), &field);
    check(&"-12.34".parse::<Bid64>().unwrap(), &field);
    check(&"-12.34".parse::<Decimal>().unwrap(), &field);
    let huge: Decimal = "1E+200000".parse().unwrap();
    let mut out = PgArgumentBuffer::default();
    assert!(huge.encode_by_ref(&mut out).is_err());
}
