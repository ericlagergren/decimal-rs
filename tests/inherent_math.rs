//! This client deliberately imports no operation traits.
use decimal::{ConversionError, Rounding, Status};

#[test]
fn constants() -> Result<(), Box<dyn std::error::Error>> {
    type C = decimal::Fixed64<3>;
    const PI: Result<C, ConversionError> = C::try_pi();
    const E: Result<C, ConversionError> = C::try_e_round(Rounding::Ceiling);
    assert_eq!(PI?.raw(), 3142);
    assert_eq!(E?.raw(), 2719);
    assert_eq!(C::try_pi_round(Rounding::Floor)?.raw(), 3141);
    assert_eq!(decimal::Fixed32::<12>::try_e(), Err(ConversionError::Range));
    const UPPER: (decimal::Dpd64, Status) = decimal::Dpd64::pi_round(Rounding::Up);
    assert_eq!(UPPER.0, "3.141592653589794".parse()?);
    assert_eq!(UPPER.1, Status::ROUNDED | Status::INEXACT);
    assert_eq!(decimal::d64::E, "2.718281828459045".parse()?);
    assert_eq!(decimal::d64::PI, "3.141592653589793".parse()?);
    assert_eq!(decimal::d64::ONE.ln(), decimal::d64::ZERO);
    assert_eq!(
        decimal::d64::ZERO.sin_cos(),
        (decimal::d64::ZERO, decimal::d64::ONE)
    );
    Ok(())
}

#[test]
fn all_formats() -> Result<(), Box<dyn std::error::Error>> {
    macro_rules! check {
        ($($t:ty),+) => {$({
            type T=$t;
            let zero="0".parse::<T>()?;
            let one="1".parse::<T>()?;
            let two="2".parse::<T>()?;
            let _:fn()->Result<T,ConversionError>=T::try_pi;
            let _:fn()->Result<T,ConversionError>=T::try_e;
            let _:fn(&T,&T,&T)->Result<T,ConversionError>=T::try_hypot3;
            let _:fn(&T,&T)->Result<T,ConversionError>=T::try_hypot;
            let _:fn(&T)->Result<T,ConversionError>=T::try_sqrt;
            let _:fn(&T)->Result<T,ConversionError>=T::try_cbrt;
            assert_eq!(one.try_log(&two)?,zero);
            assert_eq!(one.try_pow(&two)?,one);
            assert_eq!(one.try_powi(-2)?,one);
            assert_eq!(zero.try_atan2(&one)?,zero);
            assert_eq!(zero.try_sin_cos()?,(zero.clone(),one.clone()));
            for f in [T::try_ln,T::try_log2,T::try_log10,T::try_acosh,T::try_acos]{
                assert_eq!(f(&one)?,zero);
            }
            for f in [T::try_exp,T::try_exp2,T::try_cos,T::try_cos_pi,T::try_cosh]{
                assert_eq!(f(&zero)?,one);
            }
            for f in [T::try_sin,T::try_sin_pi,T::try_tan,T::try_asin,T::try_atan,T::try_sinh,T::try_tanh,T::try_asinh,T::try_atanh,T::try_ln_1p,T::try_exp_m1] {
                assert_eq!(f(&zero)?,zero);
            }
        })+};
    }
    check!(decimal::d32,decimal::d64,decimal::d96,decimal::d128,decimal::d256,
        decimal::Dpd32,decimal::Dpd64,decimal::Dpd96,decimal::Dpd128,decimal::Dpd256,
        decimal::Fixed32<2>,decimal::Fixed64<2>,decimal::Fixed96<2>,decimal::Fixed128<2>,
        decimal::Fixed256<2>,decimal::Numeric<12,2>,decimal::Compact64,decimal::Scaled96,
        decimal::Scaled128,decimal::Scaled256,decimal::DotNetDecimal);
    #[cfg(feature = "alloc")]
    check!(decimal::Decimal);
    Ok(())
}
