//! Check one-rounding multiplication on every fixed-point representation.
use numkit::{
    Compact64, ConversionError, DecimalFixed, DotNetDecimal, Fixed32, Fixed64, Fixed96, Fixed128,
    Fixed256, Numeric, Rounding, Scaled96, Scaled128, Scaled256,
};

#[test]
fn all_formats() -> Result<(), ConversionError> {
    macro_rules! check {
        ($($ty:ty),+ $(,)?) => {$({
            type T = $ty;
            const M: Result<T, ConversionError> = T::MAX.const_mul(T::ZERO, Rounding::Floor);
            const F: Result<T, ConversionError> = T::MAX.const_mul_add(T::ZERO, T::MAX, Rounding::Up);
            assert_eq!(M, T::MAX.try_mul_round(&T::ZERO, Rounding::Floor));
            assert_eq!(F, T::MAX.try_mul_add_round(&T::ZERO, &T::MAX, Rounding::Up));
            let x = "1.25".parse::<T>()?;
            let y = "-0.50".parse::<T>()?;
            for r in [Rounding::HalfEven, Rounding::HalfDown, Rounding::HalfUp, Rounding::HalfCeiling, Rounding::HalfFloor,
                Rounding::Down, Rounding::Up, Rounding::Floor, Rounding::Ceiling, Rounding::ZeroFiveUp] {
                for (a,b,c) in [(x,y,x),(T::MIN,y,x),(T::MAX,x,T::MIN),(x,T::MAX,y)] {
                    assert_eq!(a.const_mul(b,r),a.try_mul_round(&b,r));
                    assert_eq!(a.const_mul_add(b,c,r),a.checked_mul_add(b,c,r));
                    assert_eq!(a.const_mul_add(b,c,r),a.try_mul_add_round(&b,&c,r));
                }
            }
        })+};
    }
    check!(Fixed32<2>,Fixed64<2>,Fixed96<2>,Fixed128<2>,Fixed256<2>,Numeric<5,2>,Numeric<76,2>,
        Scaled96,Scaled128,Scaled256,Compact64,DotNetDecimal);
    Ok(())
}

#[test]
fn cancellation_and_mixed_products() -> Result<(), ConversionError> {
    type F = Fixed128<0>;
    const Z: Result<F, ConversionError> =
        F::MAX.const_mul_add(F::from_raw(2), F::MIN, Rounding::HalfEven);
    assert_eq!(Z?.raw(), i128::MAX - 1);
    type N = Numeric<3, 0>;
    const A: Result<N, ConversionError> = N::MAX.const_mul_add(N::MAX, N::MIN, Rounding::Down);
    assert_eq!(A, Err(ConversionError::Range));
    const M: Result<Fixed64<1>, ConversionError> =
        Fixed64::<2>::from_raw(-125).const_mul_to(Fixed64::<0>::from_raw(1), Rounding::HalfEven);
    assert_eq!(M?.raw(), -12);
    const W: Result<Scaled256, ConversionError> =
        Scaled128::new(i128::MIN, -2).checked_widening_mul(Scaled128::new(i128::MIN, 2));
    assert_eq!(W?.raw(), [0, 0, 0, 1 << 62]);
    Ok(())
}

#[test]
fn numeric_fast_path_against_full_width() -> Result<(), ConversionError> {
    macro_rules! check {
        ($p:literal, $s:expr) => {{
            type T = Numeric<$p, $s>;
            const END: Result<T, ConversionError> =
                T::MAX.const_mul_add(T::MAX, T::MAX, Rounding::Up);
            assert_eq!(END, Err(ConversionError::Range));
            for r in [
                Rounding::HalfEven,
                Rounding::HalfDown,
                Rounding::HalfCeiling,
                Rounding::HalfFloor,
                Rounding::HalfUp,
                Rounding::Down,
                Rounding::Up,
                Rounding::Floor,
                Rounding::Ceiling,
                Rounding::ZeroFiveUp,
            ] {
                let unit = T::from_i128(1)?;
                let half = T::from_i128(10i128.pow($s) / 2)?;
                for (a, b, c) in [
                    (T::MAX, T::MIN, T::MIN),
                    (unit, half, unit),
                    (T::MIN, half, T::MAX),
                    (T::MAX, half, T::MIN),
                    (T::MAX, T::MAX, T::MIN),
                    (unit, unit, T::MIN),
                ] {
                    let reference = a
                        .into_fixed()
                        .checked_mul_add(b.into_fixed(), c.into_fixed(), r)
                        .and_then(|z| T::from_raw(z.raw()));
                    assert_eq!(a.const_mul_add(b, c, r), reference);
                    assert_eq!(a.checked_mul_add(b, c, r), reference);
                }
            }
        }};
    }
    // Numerators immediately around the native division boundary.
    type C = Numeric<19, 2>;
    for n in [1_844_674_407_370_955_161i128, 1_844_674_407_370_955_162] {
        for a in [n, -n] {
            let x = C::from_i128(a)?;
            let y = C::from_i128(10)?;
            let expected = C::from_i128(a / 10)?;
            for r in [Rounding::HalfEven, Rounding::Down] {
                assert_eq!(x.const_mul_add(y, C::ZERO, r)?, expected);
                assert_eq!(x.checked_mul_add(y, C::ZERO, r)?, expected);
            }
        }
    }
    check!(19, 0);
    check!(19, 2);
    check!(19, 18);
    check!(19, 19);
    check!(20, 18);
    Ok(())
}
