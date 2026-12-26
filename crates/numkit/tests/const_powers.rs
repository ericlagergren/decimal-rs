//! Compile on the MSRV with the ordinary const-evaluation lint budget.
use numkit::{
    Bid256, ConversionError, Dpd256, Fixed64, Numeric, Rounding, Scaled128, Scaled256, Status,
};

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

/// The first two terms end on a grid point. The positive remainder is
/// smaller than half a unit, even though the input is below three.
/// See proofs/ElementaryPower.lean for the exact comparisons.
#[test]
fn eighth_power_below_three() -> Result<(), ConversionError> {
    const INPUT: &str = "2.99999999999999999999999999999999999999999999999999999999999999996";
    const UP: Result<Bid256, ConversionError> = match Bid256::const_parse_exact(INPUT) {
        Ok(x) => x.try_powi_round(8, Rounding::Up),
        Err(e) => Err(e),
    };
    let low = Bid256::parse_exact(
        "6560.999999999999999999999999999999999999999999999999999999999999300160",
    )?;
    let high = low.next_up();
    assert_eq!(UP?, high);
    let x = Bid256::parse_exact(INPUT)?;
    let eight = Bid256::parse_exact("8")?;
    let flags = Status::ROUNDED | Status::INEXACT;
    for (mode, expected) in [
        (Rounding::Down, low),
        (Rounding::Floor, low),
        (Rounding::HalfEven, low),
        (Rounding::HalfDown, low),
        (Rounding::HalfUp, low),
        (Rounding::Ceiling, high),
        (Rounding::Up, high),
        (Rounding::ZeroFiveUp, high),
    ] {
        assert_eq!(x.pow_round(eight, mode), (expected, flags), "{mode:?}");
    }
    Ok(())
}

/// (3 + 5e-68)^5 starts at 243 + 202.5e-67. The next term breaks
/// the apparent tie toward the odd coefficient, also for a negative base.
#[test]
fn fifth_power_above_midpoint() -> Result<(), ConversionError> {
    let x = Dpd256::parse_exact(
        "3.00000000000000000000000000000000000000000000000000000000000000000005",
    )?;
    let five = Dpd256::parse_exact("5")?;
    let low = Dpd256::parse_exact(
        "243.0000000000000000000000000000000000000000000000000000000000000000202",
    )?;
    let high = low.next_up();
    let flags = Status::ROUNDED | Status::INEXACT;
    for mode in [Rounding::HalfEven, Rounding::HalfDown, Rounding::HalfUp] {
        assert_eq!(x.pow_round(five, mode), (high, flags));
        assert_eq!((-x).try_powi_round(5, mode)?, -high);
    }
    assert_eq!((-x).pow_round(five, Rounding::Floor), (-high, flags));
    assert_eq!((-x).pow_round(five, Rounding::Ceiling), (-low, flags));
    Ok(())
}

/// The linear term of (4 + 1e-68)^(3/2) adds exactly 30 units.
#[test]
fn fractional_power_above_four() -> Result<(), ConversionError> {
    let x = Bid256::parse_exact(
        "4.00000000000000000000000000000000000000000000000000000000000000000001",
    )?;
    let y = Bid256::parse_exact("1.5")?;
    let low = Bid256::parse_exact(
        "8.000000000000000000000000000000000000000000000000000000000000000000030",
    )?;
    let flags = Status::ROUNDED | Status::INEXACT;
    assert_eq!(x.pow_round(y, Rounding::Down), (low, flags));
    assert_eq!(x.pow_round(y, Rounding::Up), (low.next_up(), flags));
    Ok(())
}

/// With d = 1e-76, (1+d)^(2-d) lies just below 1+2d. Exercise
/// the full-width cancellation without enabling the alloc test suite.
#[test]
fn scaled_power_cancellation() -> Result<(), ConversionError> {
    const X: &str =
        "1.0000000000000000000000000000000000000000000000000000000000000000000000000001";
    const Y: &str =
        "1.9999999999999999999999999999999999999999999999999999999999999999999999999999";
    const DOWN: Result<Scaled256, ConversionError> = match (
        Scaled256::const_parse_exact(X),
        Scaled256::const_parse_exact(Y),
    ) {
        (Ok(x), Ok(y)) => x.try_pow_round(&y, Rounding::Down),
        (Err(e), _) | (_, Err(e)) => Err(e),
    };
    let x = Scaled256::parse_exact(X)?;
    let y = Scaled256::parse_exact(Y)?;
    let high = Scaled256::parse_exact(
        "1.0000000000000000000000000000000000000000000000000000000000000000000000000002",
    )?;
    assert_eq!(DOWN?, x);
    assert_eq!(x.try_pow_round(&y, Rounding::HalfEven)?, high);
    assert_eq!(x.try_pow_round(&y, Rounding::Up)?, high);
    Ok(())
}

/// The reciprocal of 0.6 cubed repeats. Approaching from below still
/// leaves the result strictly above the terminating linear approximation.
#[test]
fn inverse_cube_below_six_tenths() -> Result<(), ConversionError> {
    let x = Bid256::parse_exact(
        "0.59999999999999999999999999999999999999999999999999999999999999999993",
    )?;
    let low = Bid256::parse_exact(
        "4.629629629629629629629629629629629629629629629629629629629629629631250",
    )?;
    let y = Bid256::parse_exact("-3")?;
    let flags = Status::ROUNDED | Status::INEXACT;
    assert_eq!(x.pow_round(y, Rounding::Floor), (low, flags));
    assert_eq!(x.pow_round(y, Rounding::Ceiling), (low.next_up(), flags));
    assert_eq!(x.try_powi_round(-3, Rounding::ZeroFiveUp)?, low.next_up());
    Ok(())
}

/// Exact integer fifth power, with 278 digits discarded to fit decimal256.
#[test]
fn dense_fifth_power() -> Result<(), ConversionError> {
    const X: &str = "3.141592653589793238462643383279502884197169399375105820974944592307816";
    const UP: Result<Bid256, ConversionError> = match Bid256::const_parse_exact(X) {
        Ok(x) => x.try_powi_round(5, Rounding::Ceiling),
        Err(e) => Err(e),
    };
    let low = Bid256::parse_exact(
        "3060196847852814532627413100434356064803007066280749905534924436862347e-67",
    )?;
    assert_eq!(UP?, low.next_up());
    let x = Bid256::parse_exact(X)?;
    let y = Bid256::parse_exact("5")?;
    let flags = Status::INEXACT | Status::ROUNDED;
    assert_eq!(x.pow_round(y, Rounding::Floor), (low, flags));
    assert_eq!(x.pow_round(y, Rounding::Ceiling), (UP?, flags));
    Ok(())
}
