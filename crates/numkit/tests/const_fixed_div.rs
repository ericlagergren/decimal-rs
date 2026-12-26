//! Exercise all const division paths, including mixed and extreme scales.
use numkit::{
    Compact64, ConversionError as Error, DecimalFixed, DotNetDecimal, Fixed32, Fixed64, Fixed96,
    Fixed128, Fixed256, Numeric, Rounding, Scaled96, Scaled128, Scaled256,
};
const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Floor,
    Rounding::Ceiling,
    Rounding::Up,
    Rounding::Down,
    Rounding::ZeroFiveUp,
];

#[test]
fn fixed_division() -> Result<(), Error> {
    macro_rules! check {
        ($($ty:ty),+ $(,)?) => {$({
            type T=$ty;
            const D:Result<T,Error>=T::MAX.const_div(T::MAX,Rounding::HalfEven);
            const R:Result<T,Error>=T::MIN.const_rem(T::MIN);
            const BAD:Result<T,Error>=T::ZERO.const_div(T::ZERO,Rounding::Down);
            assert_eq!(D,T::MAX.try_div_round(&T::MAX,Rounding::HalfEven));
            assert_eq!(R,Ok(T::ZERO));
            assert_eq!(BAD,Err(Error::DivisionByZero));
            let a="1.25".parse::<T>()?;
            let b="-2.00".parse::<T>()?;
            for (x,y) in [(a,b),(T::MIN,T::MAX),(T::MAX,a),(a,T::MIN),(b,T::ZERO),(T::ZERO,b)] {
                assert_eq!(x.const_rem(y),x.checked_rem(y));
                for mode in MODES {
                    assert_eq!(x.const_div(y,mode),x.try_div_round(&y,mode),"{x:?}/{y:?} {mode:?}");
                }
            }
            assert_eq!(a.checked_mul_exact(b)?, "-2.50".parse::<T>()?);
            assert_eq!(a.checked_div_exact(a)?, "1".parse::<T>()?);
        })+};
    }
    check!(Fixed32<2>,Fixed64<2>,Fixed96<2>,Fixed128<2>,Fixed256<2>,Numeric<19,2>,Numeric<76,2>,
        Compact64,Scaled96,Scaled128,Scaled256,DotNetDecimal);
    Ok(())
}

#[test]
fn mixed_scales() -> Result<(), Error> {
    type F = Fixed256<0>;
    const P: Result<F, Error> = F::MIN.const_mul_div_to(F::MIN, F::MIN, Rounding::HalfEven);
    assert_eq!(P, Ok(F::MIN));
    const X: F = F::from_i128(-125);
    const Y: F = F::from_i128(100);
    const N: Result<Fixed256<1>, Error> = X.const_div_to(Y, Rounding::HalfEven);
    assert_eq!(N?, Fixed256::from_i128(-12));
    const Z: Result<F, Error> = X.const_round_to_increment(F::from_i128(50), Rounding::HalfEven);
    assert_eq!(Z?, F::from_i128(-100));
    assert_eq!(
        X.const_round_to_increment(F::ZERO, Rounding::Up),
        Err(Error::Invalid)
    );
    for r in MODES {
        for (x, y, z) in [
            (X, Y, F::MIN),
            (F::MAX, F::MIN, X),
            (F::MIN, F::from_i128(-1), F::MAX),
        ] {
            assert_eq!(
                x.const_mul_div_to::<0, 0, 38>(y, z, r),
                x.checked_mul_div_to::<0, 0, 38>(y, z, r)
            );
            assert_eq!(
                x.const_div_to::<0, { -155 }>(y, r),
                x.checked_div_to::<0, { -155 }>(y, r)
            );
            assert_eq!(
                x.const_div_to::<0, 155>(y, r),
                x.checked_div_to::<0, 155>(y, r)
            );
            assert_eq!(
                x.const_round_to_increment(Y, r),
                x.checked_round_to_increment(Y, r)
            );
        }
    }
    Ok(())
}

#[test]
fn runtime_quantum() -> Result<(), Error> {
    const A: Scaled256 = Scaled256::from_i128(-17, i32::MIN);
    const B: Scaled256 = Scaled256::from_i128(3, i32::MAX);
    const R: Result<Scaled256, Error> = A.const_rem(B);
    let r = R?;
    assert_eq!((r.raw(), r.scale()), (A.checked_rem(B)?.raw(), i32::MAX));
    let zero = DotNetDecimal::new(true, 0, 28)?;
    assert_eq!(
        zero.const_rem(DotNetDecimal::ONE)?.to_bits(),
        zero.to_bits()
    );
    assert_eq!(
        DotNetDecimal::ONE.checked_div_exact(DotNetDecimal::new(false, 3, 0)?),
        Err(Error::Inexact)
    );
    for r in MODES {
        for (x, y) in [
            (A, B),
            (B, A),
            (Scaled256::MAX, Scaled256::MIN),
            (Scaled256::from_i128(1, 5), Scaled256::from_i128(8, 0)),
        ] {
            let parts = |x: Scaled256| (x.raw(), x.scale());
            assert_eq!(x.const_div(y, r).map(parts), x.checked_div(y, r).map(parts));
            assert_eq!(
                x.const_div_to(y, -3, r).map(parts),
                x.checked_div_to(y, -3, r).map(parts)
            );
            assert_eq!(
                x.const_div_exact(y).map(parts),
                x.checked_div_exact(y).map(parts)
            );
        }
    }
    Ok(())
}
