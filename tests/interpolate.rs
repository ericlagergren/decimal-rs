//! Affine interpolation, exact knots and range checks.
use decimal::{ConversionError, Dpd64, Fixed32, Fixed256, LinearTable, Rounding, Status, d64};
type Result = core::result::Result<(), Box<dyn std::error::Error>>;
#[test]
fn extreme_endpoints() -> Result {
    type Z = Fixed256<0>;
    const A: (Z, Z) = (Z::MIN, Z::MIN);
    const B: (Z, Z) = (Z::MAX, Z::MAX);
    const MID: core::result::Result<Z, ConversionError> = Z::ZERO.interpolate_exact(&A, &B);
    assert_eq!(MID?, Z::ZERO);
    for x in [Z::MIN, Z::from_i128(-1), Z::MAX] {
        assert_eq!(x.interpolate_exact(&B, &A)?, x);
    }
    assert_eq!(
        Z::ZERO.interpolate(&A, &A),
        Err(ConversionError::DivisionByZero)
    );
    let (a, b) = ((-d64::MAX, d64::MAX), (d64::MAX, -d64::MAX));
    assert_eq!(d64::ONE.interpolate_exact(&a, &b)?, -d64::ONE);
    Ok(())
}
#[test]
fn round_once_and_extrapolate() -> Result {
    type Z = Fixed32<0>;
    let f = Z::from_raw;
    let (a, b) = ((f(0), f(0)), (f(3), f(2)));
    assert_eq!(f(1).interpolate(&a, &b)?, f(1));
    assert_eq!(f(6).interpolate_exact(&a, &b)?, f(4));
    assert_eq!(
        f(1).interpolate_exact(&a, &b),
        Err(ConversionError::Inexact)
    );
    let (v, s) = f(1).interpolate_round(&b, &a, Rounding::Floor)?;
    assert_eq!(v, f(0));
    assert!(s.contains(Status::INEXACT));
    Ok(())
}
#[test]
fn table() -> Result {
    let points = [
        (Dpd64::ZERO, Dpd64::ONE),
        (Dpd64::ONE, "2.00".parse()?),
        ("4".parse()?, "8".parse()?),
    ];
    let t = LinearTable::new(&points)?;
    assert_eq!(
        t.at(&Dpd64::ONE)?.to_bits(),
        "2.00".parse::<Dpd64>()?.to_bits()
    );
    assert_eq!(t.at(&"2".parse()?)?, "4".parse()?);
    assert_eq!(t.at(&"5".parse()?), Err(ConversionError::Range));
    assert_eq!(t.at(&"-1".parse()?), Err(ConversionError::Range));
    assert_eq!(t.at(&Dpd64::NAN), Err(ConversionError::NonFinite));
    assert!(LinearTable::new(&[points[1], points[0]]).is_err());
    assert!(LinearTable::new(&[points[0]; 2]).is_err());
    Ok(())
}
#[cfg(feature = "alloc")]
#[test]
fn context() -> Result {
    use decimal::{Context, Decimal};
    let a = (Decimal::ZERO, Decimal::ZERO);
    let b = (Decimal::from(3), Decimal::ONE);
    let mut cx = Context::new(5)?;
    assert_eq!(cx.interpolate(&Decimal::ONE, &a, &b)?, "0.33333".parse()?);
    assert!(cx.status().contains(Status::INEXACT));
    Ok(())
}
