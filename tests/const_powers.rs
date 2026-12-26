//! Compile on the MSRV with the ordinary const-evaluation lint budget.
use decimal::{Bid256, ConversionError, Fixed64, Numeric, Rounding, Scaled128, Status};

#[test]
fn exact_and_irrational() -> Result<(), ConversionError> {
    type F = Fixed64<8>;
    const TWO: F = F::from_raw(200_000_000);
    const THREE: F = F::from_raw(300_000_000);
    const P: Result<F, ConversionError> = TWO.try_powi(-3);
    const Q: Result<F, ConversionError> = TWO.try_pow(&F::from_raw(125_000_000));
    const L: Result<F, ConversionError> = THREE.try_log(&TWO);
    const LN: Result<F, ConversionError> = TWO.try_ln_round(Rounding::Ceiling);
    const EXP: Result<F, ConversionError> = THREE.try_exp();
    const BAD: Result<F, ConversionError> = THREE.try_log(&F::from_raw(100_000_000));
    const R: Result<F, ConversionError> =
        F::from_raw(400_000_000).try_pow_round(&F::from_raw(150_000_000), Rounding::Floor);
    const NINES: (Bid256, Status) = Bid256::MAX.pow_round(Bid256::ZERO, Rounding::Up);
    assert_eq!(R?.raw(), 800_000_000);
    assert_eq!(NINES, (Bid256::ONE, Status::EMPTY));
    assert_eq!(P?.raw(), 12_500_000);
    assert_eq!(Q?.raw(), 237_841_423);
    assert_eq!(L?.raw(), 158_496_250);
    assert_eq!(LN?.raw(), 69_314_719);
    assert_eq!(EXP?.raw(), 2_008_553_692);
    assert_eq!(BAD, Err(ConversionError::NonFinite));
    Ok(())
}

#[test]
fn boundaries() -> Result<(), ConversionError> {
    type N = Numeric<76, 60>;
    const LN: Result<N, ConversionError> =
        match N::const_parse_exact("1.99999999999999999999999999999999999999999999") {
            Ok(x) => x.try_ln(),
            Err(e) => Err(e),
        };
    const TINY: Scaled128 = Scaled128::new(1, 200);
    const EM1: Result<Scaled128, ConversionError> = TINY.try_exp_m1_round(Rounding::Up);
    const LOG1P: Result<Scaled128, ConversionError> = TINY.try_ln_1p_round(Rounding::Floor);
    const MIN: Result<Bid256, ConversionError> = Bid256::ONE.try_powi(i32::MIN);
    assert_eq!(
        LN?,
        N::parse_exact("0.693147180559945309417232121458176568075500129360255254120680")?
    );
    assert!(EM1? > TINY);
    assert!(LOG1P? < TINY);
    assert_eq!(MIN?, Bid256::ONE);
    Ok(())
}
