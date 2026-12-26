//! The driver traits hand the unchanged field to the codec.
#![cfg(test)]

use bytes::BytesMut;
use numkit::{Bid64, Decimal, Fixed64, Numeric, Scaled128};
use postgres_types::{FromSql, IsNull, ToSql, Type};

fn check<T: ToSql + for<'a> FromSql<'a> + ToString>(x: &T, field: &[u8]) {
    let mut out = BytesMut::from(&[7][..]);
    let null = x.to_sql_checked(&Type::NUMERIC, &mut out).unwrap();
    assert!(matches!(null, IsNull::No));
    assert_eq!(
        out.split_first(),
        Some((&7, field)),
        "appends to the buffer"
    );
    let y = T::from_sql(&Type::NUMERIC, field).unwrap();
    assert_eq!(y.to_string(), x.to_string());
    for ty in [Type::FLOAT8, Type::TEXT, Type::INT8, Type::MONEY] {
        assert!(!<T as ToSql>::accepts(&ty) && !<T as FromSql<'_>>::accepts(&ty));
        assert!(x.to_sql_checked(&ty, &mut BytesMut::new()).is_err());
    }
}

#[test]
fn numeric_fields() {
    let field = [0, 2, 0, 0, 0x40, 0, 0, 2, 0, 12, 0x0d, 0x48];
    check(&Fixed64::<2>::from_raw(-1234), &field);
    check(&Numeric::<4, 2>::from_i128(-1234).unwrap(), &field);
    check(&Scaled128::new(-1234, 2), &field);
    check(&"-12.34".parse::<Bid64>().unwrap(), &field);
    check(&"-12.34".parse::<Decimal>().unwrap(), &field);
    check(&Bid64::NAN, &[0, 0, 0, 0, 0xc0, 0, 0, 0]);
    assert!(Fixed64::<1>::from_sql(&Type::NUMERIC, &field).is_err());
    let huge: Decimal = "1E+200000".parse().unwrap();
    assert!(
        huge.to_sql_checked(&Type::NUMERIC, &mut BytesMut::new())
            .is_err()
    );
}
