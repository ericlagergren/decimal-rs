//! Signed 32-bit coefficient boundaries and tie handling.
use decimal::{ConversionError, DecimalConvert, Fixed32, Fixed128, Rounding};

#[test]
fn limits() -> Result<(), ConversionError> {
    type T = Fixed32<2>;
    const MIN: T = T::from_raw(i32::MIN);
    let max = T::from_raw(i32::MAX);
    assert_eq!(MIN.to_string(), "-21474836.48");
    assert_eq!("21474836.47".parse(), Ok(max));
    assert_eq!("21474836.48".parse::<T>(), Err(ConversionError::Range));
    assert_eq!(MIN.checked_neg(), Err(ConversionError::Range));
    assert_eq!(max.checked_add(T::from_raw(1)), Err(ConversionError::Range));
    assert_eq!(MIN.checked_rem(T::from_raw(-1))?.raw(), 0);
    assert_eq!(
        T::try_from_exact(&Fixed128::<3>::from_raw(1230))?.raw(),
        123
    );
    assert_eq!(
        T::from_raw(125)
            .checked_mul(T::from_raw(50), Rounding::HalfEven)?
            .raw(),
        62
    );
    assert_eq!(Fixed32::<-2>::from_raw(3).to_string(), "300");
    Ok(())
}
