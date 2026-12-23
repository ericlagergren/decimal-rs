//! Ordinary and worst-branch inputs under the default evaluator budget.
use decimal::{Bid64, Bid128, ConversionError, Fixed64};

#[test]
fn gaussian() -> Result<(), Box<dyn std::error::Error>> {
    const CENTER: Result<Bid128, ConversionError> = match Bid128::parse_exact("7.999969482421875") {
        Ok(x) => x.try_erfc(),
        Err(e) => Err(e),
    };
    const TAIL: Result<Bid128, ConversionError> = match Bid128::parse_exact("8") {
        Ok(x) => x.try_erfc(),
        Err(e) => Err(e),
    };
    const ERF: Result<Bid64, ConversionError> = Bid64::ONE.try_erf();
    assert_eq!(ERF?, "0.8427007929497149".parse()?);
    assert!(CENTER? > TAIL?);
    assert_eq!(TAIL?, "1.122429717298292707996788844317028e-29".parse()?);
    Ok(())
}

#[test]
fn real_gamma() -> Result<(), Box<dyn std::error::Error>> {
    const REFLECT: Result<Bid128, ConversionError> = match Bid128::parse_exact("-1.5") {
        Ok(x) => x.try_gamma(),
        Err(e) => Err(e),
    };
    const FACT: Result<Fixed64<0>, ConversionError> = Fixed64::from_raw(10).try_gamma();
    const POLE: Result<Bid64, ConversionError> = Bid64::ONE.with_sign(true).try_gamma();
    assert_eq!(REFLECT?, "2.363271801207354703064223311121527".parse()?);
    assert_eq!(FACT?.raw(), 362880);
    assert!(POLE?.is_nan());
    Ok(())
}
