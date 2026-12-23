//! Concrete IEEE entry points retain the two-endpoint rounding check.
use decimal::{Bid64, Bid128, ConversionError, Dpd256, Fixed128, Rounding, Status};

#[test]
fn flags_and_quantum() -> Result<(), Box<dyn std::error::Error>> {
    const EXP: Bid128 = Bid128::ONE.exp();
    const LOG: (Bid64, Status) = Bid64::ZERO.ln_round(Rounding::Ceiling);
    const INVALID: (Bid64, Status) = Bid64::ONE.with_sign(true).ln_round(Rounding::Floor);
    const ROOT: (Dpd256, Status) = Dpd256::ONE.exp2_round(Rounding::Down);
    const LN: (Bid64, Status) = Bid64::ONE.ln_1p_round(Rounding::Floor);
    assert_eq!(EXP, Bid128::E);
    assert_eq!(LOG.1, Status::DIVISION_BY_ZERO);
    assert!(LOG.0.is_infinite());
    assert!(INVALID.0.is_nan());
    assert_eq!(INVALID.1, Status::INVALID_OPERATION);
    assert_eq!(ROOT, ("2".parse()?, Status::EMPTY));
    assert_eq!(
        LN,
        (
            "0.6931471805599453".parse()?,
            Status::INEXACT | Status::ROUNDED
        )
    );
    Ok(())
}

#[test]
fn ordinary_angles() -> Result<(), Box<dyn std::error::Error>> {
    type F = Fixed128<9>;
    const HALF: F = F::from_raw(500_000_000);
    const ASIN: Result<F, ConversionError> = HALF.try_asin();
    const ATAN: Bid64 = Bid64::ONE.atan2(Bid64::ONE);
    const COSH: Result<F, ConversionError> = HALF.try_cosh();
    const ACOSH: Result<F, ConversionError> = F::from_raw(2_000_000_000).try_acosh();
    const TANH: Result<Dpd256, ConversionError> = Dpd256::ONE.try_tanh();
    const POLE: (Bid64, Status) = Bid64::ONE.atanh_round(Rounding::HalfEven);
    assert_eq!(ASIN?.raw(), 523_598_776);
    assert_eq!(ATAN, "0.7853981633974483".parse()?);
    assert_eq!(COSH?.raw(), 1_127_625_965);
    assert_eq!(ACOSH?.raw(), 1_316_957_897);
    assert_eq!(
        TANH?,
        "0.7615941559557648881194582826047935904127685972579365515968105001219532".parse()?
    );
    assert_eq!(POLE.1, Status::DIVISION_BY_ZERO);
    Ok(())
}
