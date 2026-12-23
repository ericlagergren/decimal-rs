//! Compile-time rounding and exponent limits.
use decimal::{
    Bid64, ConversionError, Dpd256, Fixed64, Fixed256, Numeric, Rounding, Scaled128, Status,
};

#[test]
fn integral() -> Result<(), ConversionError> {
    type T = Fixed64<2>;
    const X: T = T::from_raw(-125);
    const LO: Result<T, ConversionError> = X.try_floor();
    const HI: Result<T, ConversionError> = X.try_ceil();
    const Z: Result<T, ConversionError> = X.try_trunc();
    const HALF: Result<T, ConversionError> = X.try_quantize(1, Rounding::HalfEven);
    assert_eq!(LO?.raw(), -200);
    assert_eq!(HI?.raw(), -100);
    assert_eq!(Z?, HI?);
    assert_eq!(HALF?.raw(), -120);
    const LARGE: Result<Fixed256<2>, ConversionError> =
        Fixed256::from_i128(1).try_quantize(i64::MIN, Rounding::Up);
    assert_eq!(LARGE, Err(ConversionError::Range));
    const OVER: Result<Numeric<3, 2>, ConversionError> = Numeric::MAX.try_ceil();
    assert_eq!(OVER, Err(ConversionError::Range));
    const SMALL: Result<Scaled128, ConversionError> = Scaled128::new(-1, i32::MAX).try_floor();
    assert_eq!(SMALL?, Scaled128::new(-1, 0));
    Ok(())
}

#[test]
fn native() {
    const X: Bid64 = Bid64::PI;
    const F: Bid64 = X.floor();
    const C: Bid64 = X.ceil();
    const T: Bid64 = X.trunc();
    const Q: (Bid64, Status) = X.quantize_round(2, Rounding::HalfEven);
    const Y: (Dpd256, Status) = Dpd256::ONE.scaleb_round(-1, Rounding::HalfEven);
    const BAD: (Dpd256, Status) = Dpd256::MAX.quantize_round(i64::MAX, Rounding::Floor);
    assert_eq!(F.to_string(), "3");
    assert_eq!(C.to_string(), "4");
    assert_eq!(T, F);
    assert_eq!(Q.0.to_string(), "3.14");
    assert_eq!(Q.1, Status::INEXACT | Status::ROUNDED);
    assert_eq!(Y.0.to_string(), "0.1");
    assert!(BAD.0.is_nan());
    assert_eq!(BAD.1, Status::INVALID_OPERATION);
}
