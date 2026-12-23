//! Negative and extreme fixed scales.
use decimal::{
    ConversionError, DecimalArithmetic, DecimalConvert, DecimalExp, DecimalTrig, Fixed64, Fixed96,
    Fixed128, Rounding,
};

#[test]
fn thousands() -> Result<(), ConversionError> {
    type K = Fixed64<-3>;
    let a = K::from_raw(25);
    assert_eq!("25000".parse(), Ok(a));
    assert_eq!(a.to_string(), "25000");
    assert_eq!("25001".parse::<K>(), Err(ConversionError::Inexact));
    assert_eq!(a.try_mul(&a)?.raw(), 625000);
    assert_eq!(a.try_mul_add(&a, &a)?.raw(), 625025);
    assert_eq!(Fixed96::<0>::try_from_exact(&a)?.raw(), 25000);
    let q = K::from_raw(2500);
    let d = K::from_raw(1);
    assert_eq!(q.checked_div(d, Rounding::HalfEven)?.raw(), 2);
    assert_eq!(q.checked_div(d, Rounding::HalfUp)?.raw(), 3);
    assert_eq!(q.checked_neg()?.checked_div(d, Rounding::Floor)?.raw(), -3);
    assert_eq!(
        q.try_div(&K::default()),
        Err(ConversionError::DivisionByZero)
    );
    Ok(())
}

#[test]
fn endpoints() -> Result<(), ConversionError> {
    type Large = Fixed128<{ i16::MIN }>;
    let x = Large::from_raw(1);
    assert_eq!("1e32768".parse(), Ok(x));
    assert_eq!(x.try_mul(&x), Err(ConversionError::Range));
    assert_eq!(x.try_div(&x)?.raw(), 0);
    assert_eq!(x.checked_div(x, Rounding::Up)?.raw(), 1);
    assert_eq!(x.try_exp(), Err(ConversionError::Range));
    assert_eq!(x.try_sin()?.raw(), 0);
    let t = Fixed128::<{ i16::MAX }>::from_raw(1);
    assert_eq!("1e-32767".parse(), Ok(t));
    assert_eq!(t.try_div(&t), Err(ConversionError::Range));
    assert_eq!(t.checked_mul(t, Rounding::Ceiling)?.raw(), 1);
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn decimal_round_trip() -> Result<(), ConversionError> {
    use decimal::Decimal;
    let x = Decimal::new(-155, 0);
    let y = Fixed64::<-1>::round_from(&x, Rounding::HalfEven)?;
    assert_eq!(y.raw(), -16);
    assert_eq!(Decimal::from(y), Decimal::from(-160));
    Ok(())
}
