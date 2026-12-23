//! Single-rounding sample integration.
use decimal::{
    ConversionError, Dpd64, Fixed32, Fixed64, Fixed256, InterchangeContext,
    Quadrature::{Simpson, Trapezoid},
    Rounding, Status, d64,
};
type Result = core::result::Result<(), Box<dyn std::error::Error>>;
#[test]
fn cubic_and_reverse() -> Result {
    type F = Fixed64<0>;
    const AREA: core::result::Result<F, ConversionError> = F::integrate_exact(
        &[F::ZERO, F::from_raw(1), F::from_raw(8)],
        F::from_raw(1),
        Simpson,
    );
    assert_eq!(AREA?.raw(), 4);
    let y = [0, 1, 8, 27, 64].map(F::from_raw);
    assert_eq!(F::integrate_exact(&y, F::from_raw(-1), Simpson)?.raw(), -64);
    assert_eq!(F::integrate_exact(&y, F::from_raw(1), Trapezoid)?.raw(), 68);
    Ok(())
}
#[test]
fn single_rounding() -> Result {
    type F = Fixed32<1>;
    let h = F::from_raw(5);
    let y = [1, 3, 1].map(F::from_raw);
    assert_eq!(F::integrate_exact(&y, h, Trapezoid)?.raw(), 2);
    assert_eq!(
        F::integrate_exact(&y, h, Simpson),
        Err(ConversionError::Inexact)
    );
    assert_eq!(
        F::integrate_round(&y, h, Simpson, Rounding::Ceiling)?
            .0
            .raw(),
        3
    );
    type Z = Fixed256<0>;
    assert_eq!(
        Z::integrate_exact(&[Z::MIN, Z::MAX, Z::MIN], Z::MIN, Trapezoid),
        Err(ConversionError::Range)
    );
    assert_eq!(
        Z::integrate_exact(&[Z::MIN, Z::MAX, Z::MIN], Z::MAX, Trapezoid)?,
        Z::MAX.checked_neg()?
    );
    Ok(())
}
#[test]
fn flags_invalid_and_cancellation() -> Result {
    let mut cx = InterchangeContext::default();
    let samples = [d64::ZERO, d64::ONE, d64::ZERO];
    let _ = cx.integrate(&samples, d64::ONE, Simpson)?;
    assert!(cx.status().contains(Status::INEXACT));
    assert_eq!(
        Dpd64::integrate(&[Dpd64::MAX, Dpd64::MAX], Dpd64::ONE, Trapezoid)?,
        Dpd64::MAX
    );
    assert_eq!(
        d64::integrate(&[d64::MAX, -d64::MAX], d64::MAX, Trapezoid)?,
        d64::ZERO
    );
    assert_eq!(
        d64::integrate(&[d64::NAN, d64::ZERO], d64::ONE, Trapezoid),
        Err(ConversionError::NonFinite)
    );
    assert_eq!(
        d64::integrate(&[d64::ZERO; 4], d64::ONE, Simpson),
        Err(ConversionError::Invalid)
    );
    assert_eq!(
        d64::integrate(&[], d64::ONE, Trapezoid),
        Err(ConversionError::Invalid)
    );
    Ok(())
}
#[cfg(feature = "alloc")]
#[test]
fn precision() -> Result {
    use decimal::{Context, Decimal, DecimalQuadrature};
    let y = [Decimal::ZERO, Decimal::ONE, Decimal::ZERO];
    let mut cx = Context::new(3)?;
    assert_eq!(cx.integrate(&y, &Decimal::ONE, Simpson)?, "1.33".parse()?);
    assert_eq!(
        Decimal::try_integrate_exact(&y, Decimal::ONE, Simpson),
        Err(ConversionError::Inexact)
    );
    Ok(())
}
