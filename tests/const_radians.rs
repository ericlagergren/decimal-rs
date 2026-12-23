//! Radian and half-turn methods work in ordinary constant expressions.
use decimal::{Bid64, Bid128, ConversionError, Dpd256, Fixed64, Rounding, Scaled128, Status};

#[test]
fn components() -> Result<(), Box<dyn std::error::Error>> {
    type F = Fixed64<9>;
    const ONE: F = F::from_raw(1_000_000_000);
    const PAIR: Result<(F, F), ConversionError> = ONE.try_sin_cos();
    const T: Result<F, ConversionError> = ONE.try_tan_round(Rounding::Floor);
    const FAST: (Bid64, Bid64) = Bid64::ONE.sin_cos();
    const DIRECTED: (Bid128, Status) = Bid128::ONE.sin_round(Rounding::Ceiling);
    const HUGE: (Bid128, Bid128) = Bid128::MAX.sin_cos();
    assert_eq!(PAIR?, (F::from_raw(841_470_985), F::from_raw(540_302_306)));
    assert_eq!(T?.raw(), 1_557_407_724);
    assert_eq!(
        FAST,
        ("0.8414709848078965".parse()?, "0.5403023058681397".parse()?)
    );
    assert_eq!(DIRECTED.0, "0.8414709848078965066525023216302990".parse()?);
    assert_eq!(DIRECTED.1, Status::INEXACT | Status::ROUNDED);
    assert_eq!(HUGE, (Bid128::MAX.sin(), Bid128::MAX.cos()));
    Ok(())
}

#[test]
fn half_turns() -> Result<(), ConversionError> {
    const HALF: Scaled128 = Scaled128::new(5, 1);
    const SIN: Result<Scaled128, ConversionError> = HALF.try_sin_pi();
    const COS: Result<Scaled128, ConversionError> = HALF.try_cos_pi();
    const EXACT: (Dpd256, Status) = Dpd256::ONE.cos_pi_round(Rounding::Up);
    assert_eq!(SIN?, Scaled128::new(1, 0));
    assert_eq!(COS?, Scaled128::new(0, 0));
    assert_eq!(EXACT, (Dpd256::ONE.with_sign(true), Status::EMPTY));
    Ok(())
}

#[cfg(not(feature = "alloc"))]
#[test]
fn table_limits() {
    const OUTSIDE: (Dpd256, Status) = Dpd256::MAX.sin_round(Rounding::HalfEven);
    const INSIDE: Dpd256 = Dpd256::ONE.tan();
    const WIDE: Result<Scaled128, ConversionError> = Scaled128::new(1, -40_000).try_cos();
    assert!(OUTSIDE.0.is_nan());
    assert_eq!(OUTSIDE.1, Status::INSUFFICIENT_STORAGE);
    assert_eq!(WIDE, Err(ConversionError::Range));
    assert_eq!(INSIDE, Dpd256::ONE.tan());
}
