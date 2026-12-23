//! Independent Gaussian reference values from tools/gaussian.py.
use decimal::{DecimalSpecial, Dpd128, Fixed64, Scaled128, d64, d256};
type Result = core::result::Result<(), Box<dyn std::error::Error>>;

#[test]
fn reference_values() -> Result {
    for line in include_str!("gaussian.txt").lines() {
        let mut fields = line.split_whitespace();
        let x = fields.next().ok_or("x")?;
        let e = fields.next().ok_or("erf")?;
        let c = fields.next().ok_or("erfc")?;
        macro_rules! check {
            ($t:ty) => {{
                let value = x.parse::<$t>()?;
                assert_eq!(value.try_erf()?, e.parse::<$t>()?, "erf({x})");
                assert_eq!(value.try_erfc()?, c.parse::<$t>()?, "erfc({x})");
            }};
        }
        check!(d64);
        check!(Dpd128);
        check!(d256);
        #[cfg(feature = "alloc")]
        {
            use decimal::{Context, Decimal};
            let a = x.parse::<Decimal>()?;
            for digits in [7, 34, 100] {
                let mut cx = Context::new(digits)?;
                let expected_e = cx.round(&e.parse()?);
                let expected_c = cx.round(&c.parse()?);
                assert_eq!(cx.erf(&a), expected_e, "erf({x}) at {digits}");
                assert_eq!(cx.erfc(&a), expected_c, "erfc({x}) at {digits}");
            }
        }
    }
    Ok(())
}

#[test]
fn tails_and_special_values() -> Result {
    let x = "10".parse::<d64>()?;
    assert_eq!(x.try_erf()?, d64::ONE);
    assert!(x.try_erfc()? > d64::ZERO);
    assert_eq!(d64::INFINITY.try_erfc()?, d64::ZERO);
    assert_eq!((-d64::INFINITY).try_erfc()?, "2".parse()?);
    assert!(d64::NAN.try_erf()?.is_nan());
    assert!((-d64::ZERO).try_erf()?.is_sign_negative());
    assert_eq!(
        "1e-300".parse::<d64>()?.try_erf()?,
        "1.128379167095513e-300".parse()?
    );
    assert_eq!(
        Fixed64::<8>::from_raw(100_000_000).try_erf()?.raw(),
        84_270_079
    );
    assert_eq!(Scaled128::new(1, i32::MIN).try_erfc()?, Scaled128::ZERO);
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn guarded_limits() -> Result {
    use decimal::{Context, Decimal, Rounding, Status};
    let mut cx = Context::new(5)?.with_rounding(Rounding::Floor);
    let huge = "1e10000000".parse::<Decimal>()?;
    assert_eq!(cx.erf(&huge), "0.99999".parse()?);
    assert!(cx.status().contains(Status::INEXACT));
    assert_eq!(
        cx.erfc(&"1e-10000000".parse::<Decimal>()?),
        "0.99999".parse()?
    );
    assert_eq!(cx.erfc(&huge), Decimal::ZERO);
    assert!(cx.status().contains(Status::UNDERFLOW));
    assert_eq!(
        cx.erf(&"1e-500".parse::<Decimal>()?),
        "1.1283e-500".parse()?
    );
    Ok(())
}
