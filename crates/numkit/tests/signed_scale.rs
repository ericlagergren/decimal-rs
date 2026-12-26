//! Negative and extreme fixed scales.
use numkit::{
    ConversionError, DecimalArithmetic, DecimalConvert, Fixed64, Fixed96, Fixed128, Rounding,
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
    use numkit::Decimal;
    let x = Decimal::new(-155, 0);
    let y = Fixed64::<-1>::round_from(&x, Rounding::HalfEven)?;
    assert_eq!(y.raw(), -16);
    assert_eq!(Decimal::from(y), Decimal::from(-160));
    Ok(())
}

#[test]
fn negative_scale_rounding() -> Result<(), ConversionError> {
    type T = Fixed128<-1>;
    for r in [
        Rounding::HalfEven,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
        Rounding::Up,
        Rounding::Down,
        Rounding::Floor,
        Rounding::Ceiling,
        Rounding::ZeroFiveUp,
    ] {
        for a in [0, 1, -1, 49, 50, 51, 55, 110, -110, i128::MAX, i128::MIN] {
            for b in [-2, -1, 0, 1, 2, i128::MAX / 5, i128::MAX / 5 + 1, i128::MIN] {
                let x = T::from_raw(a);
                let y = T::from_raw(b);
                // Fixed256 has enough room even for the scaled divisor.
                let u = numkit::Fixed256::<-1>::try_from_exact(&x)?;
                let v = numkit::Fixed256::<-1>::try_from_exact(&y)?;
                let want = u.checked_div(v, r).and_then(|z| T::try_from_exact(&z));
                assert_eq!(x.checked_div(y, r), want, "{a} / {b} ({r:?})");
                let product = a
                    .checked_mul(b)
                    .and_then(|z| z.checked_mul(10))
                    .map(T::from_raw)
                    .ok_or(ConversionError::Range);
                assert_eq!(x.checked_mul(y, r), product);
            }
        }
    }
    Ok(())
}

#[test]
fn oversized_factor() -> Result<(), ConversionError> {
    type T = Fixed128<{ i16::MIN }>;
    let a = T::from_raw(i128::MIN);
    let z = T::from_raw(0);
    assert_eq!(a.try_mul(&z)?, z);
    assert_eq!(z.try_mul(&a)?, z);
    assert_eq!(z.try_div(&z), Err(ConversionError::DivisionByZero));
    assert_eq!(a.checked_div(T::from_raw(1), Rounding::Floor)?.raw(), -1);
    assert_eq!(a.checked_div(a, Rounding::ZeroFiveUp)?.raw(), 1);
    Ok(())
}

#[test]
fn pointer_sized_integers() -> Result<(), ConversionError> {
    // Narrow after removing the scale, even when the raw value needs more bits.
    type T = Fixed128<1>;
    for n in [isize::MIN, isize::MAX] {
        let x = T::try_from(n)?;
        assert_eq!(x.raw(), (n as i128) * 10);
        assert_eq!(isize::try_from(x)?, n);
    }
    for n in [isize::MIN as i128 - 1, isize::MAX as i128 + 1] {
        assert_eq!(
            isize::try_from(T::try_from(n)?),
            Err(ConversionError::Range)
        );
    }
    let x = T::try_from(usize::MAX)?;
    assert_eq!(usize::try_from(x)?, usize::MAX);
    let above = T::try_from(usize::MAX as u128 + 1)?;
    assert_eq!(usize::try_from(above), Err(ConversionError::Range));
    Ok(())
}
