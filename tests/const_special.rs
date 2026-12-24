//! Ordinary and worst-branch inputs under the default evaluator budget.
use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalSpecial, DotNetDecimal,
    Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric,
    Scaled96, Scaled128, Scaled256,
};

#[test]
fn gaussian() -> Result<(), Box<dyn std::error::Error>> {
    const CENTER: Result<Bid128, ConversionError> =
        match Bid128::const_parse_exact("7.999969482421875") {
            Ok(x) => x.const_try_erfc(),
            Err(e) => Err(e),
        };
    const TAIL: Result<Bid128, ConversionError> = match Bid128::const_parse_exact("8") {
        Ok(x) => x.const_try_erfc(),
        Err(e) => Err(e),
    };
    const ERF: Result<Bid64, ConversionError> = Bid64::ONE.const_try_erf();
    assert_eq!(ERF?, "0.8427007929497149".parse()?);
    assert!(CENTER? > TAIL?);
    assert_eq!(TAIL?, "1.122429717298292707996788844317028e-29".parse()?);
    Ok(())
}

#[test]
fn real_gamma() -> Result<(), Box<dyn std::error::Error>> {
    const REFLECT: Result<Bid128, ConversionError> = match Bid128::const_parse_exact("-1.5") {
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

#[test]
fn gaussian_dispatch() -> Result<(), Box<dyn std::error::Error>> {
    macro_rules! check {
        ($($t:ty),+) => { $({
            type T = $t;
            const ZERO: Result<T, ConversionError> = T::ZERO.const_try_erf();
            const ONE: Result<T, ConversionError> = T::ZERO.const_try_erfc();
            assert_eq!(ZERO, T::ZERO.try_erf());
            assert_eq!(ONE, T::ZERO.try_erfc());
            for s in ["7.99", "8", "-8", "10.25", "18", "63.99", "64", "100"] {
                let x = s.parse::<T>()?;
                let erf = x.const_try_erf();
                let erfc = x.const_try_erfc();
                assert_eq!(x.try_erf(), erf, "{} erf({s})", stringify!($t));
                assert_eq!(x.try_erfc(), erfc, "{} erfc({s})", stringify!($t));
                assert_eq!(DecimalSpecial::try_erf(&x), erf);
                assert_eq!(DecimalSpecial::try_erfc(&x), erfc);
            }
        })+ };
    }
    check!(
        Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256,
        Fixed32<2>, Fixed64<8>, Fixed96<20>, Fixed128<32>, Fixed256<60>,
        Scaled96, Scaled128, Scaled256, Numeric<70,48>, Compact64, DotNetDecimal
    );
    Ok(())
}

#[test]
fn gaussian_interchange_bits() -> Result<(), Box<dyn std::error::Error>> {
    for s in [
        "-0",
        "0",
        "-inf",
        "inf",
        "-NaN123",
        "sNaN55",
        "7.999999999999999999999999999999999",
        "8.000000000000000000000000000000001",
        "-17.99999",
        "63.99999999",
        "64",
        "99999",
        "100000",
    ] {
        let x = s.parse::<Bid256>()?;
        assert_eq!(x.try_erf()?.to_bits(), x.const_try_erf()?.to_bits(), "{s}");
        assert_eq!(
            x.try_erfc()?.to_bits(),
            x.const_try_erfc()?.to_bits(),
            "{s}"
        );
    }
    Ok(())
}
