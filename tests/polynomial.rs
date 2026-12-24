//! Fused evaluation, rounding and derivative independence.
use core::{fmt::Debug, str::FromStr};

use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalMath,
    DecimalPolynomial, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64,
    Fixed96, Fixed128, Fixed256, InterchangeContext, Numeric, Rounding, Scaled96, Scaled128,
    Scaled256, Status,
};

type Result = core::result::Result<(), Box<dyn std::error::Error>>;
fn check<T: DecimalMath + Debug + FromStr<Err: std::error::Error + 'static>>() -> Result {
    let x = "1.5".parse::<T>()?;
    let c = ["2".parse()?, "-3".parse()?, "1".parse()?];
    assert_eq!(x.try_polyval(&c)?, "1".parse()?);
    assert_eq!(
        x.try_polyval_with_derivative(&c)?,
        ("1".parse()?, "3".parse()?)
    );
    assert_eq!(
        x.try_polyval_with_derivative(&[])?,
        ("0".parse()?, "0".parse()?)
    );
    assert_eq!(
        x.try_polyval_with_derivative(&["2".parse()?])?,
        ("2".parse()?, "0".parse()?)
    );
    Ok(())
}

#[test]
fn all_formats() -> Result {
    macro_rules! cases { ($($t:ty),*)=>{$(check::<$t>()?;)*}; }
    cases!(Bid32,Bid64,Bid96,Bid128,Bid256,Dpd32,Dpd64,Dpd96,Dpd128,Dpd256,
        Fixed32<2>,Fixed64<2>,Fixed96<2>,Fixed128<2>,Fixed256<2>,Numeric<9,2>,
        Compact64,Scaled96,Scaled128,Scaled256,DotNetDecimal);
    #[cfg(feature = "alloc")]
    check::<decimal::Decimal>()?;
    Ok(())
}

#[test]
fn fixed_rounding_and_overflow() -> Result {
    type T = Fixed32<1>;
    let x = T::from_raw(5);
    let c = [T::from_raw(1), T::from_raw(1)];
    // .1 * .5 + .1 = .15. Rounding the product first would give .1.
    assert_eq!(x.try_polyval(&c)?.raw(), 2);
    assert_eq!(x.try_polyval_round(&c, Rounding::Floor)?.raw(), 1);
    let one = T::from_raw(10);
    let c = [T::MAX, T::ZERO, T::ZERO];
    assert_eq!(one.try_polyval(&c)?, T::MAX);
    assert_eq!(
        one.try_polyval_with_derivative(&c),
        Err(ConversionError::Range)
    );
    assert_eq!(one.try_polyval(&[T::MAX, one]), Err(ConversionError::Range));
    Ok(())
}

#[test]
fn ieee_flags_and_constants() -> Result {
    let mut cx = InterchangeContext::default();
    let c = [Bid64::MAX, Bid64::ZERO, Bid64::ZERO];
    assert_eq!(cx.polyval(Bid64::ONE, &c), Bid64::MAX);
    // The preferred exponent of the zero addend discards only zeros.
    assert_eq!(cx.clear_status(), Status::ROUNDED);
    let (v, d) = cx.polyval_with_derivative(Bid64::ONE, &c);
    assert_eq!(v, Bid64::MAX);
    assert!(d.is_infinite() && cx.status().contains(Status::OVERFLOW));
    cx.clear_status();
    assert_eq!(
        cx.polyval_with_derivative(Dpd64::INFINITY, &[Dpd64::ONE, Dpd64::ONE]),
        (Dpd64::INFINITY, Dpd64::ONE)
    );
    assert_eq!(cx.status(), Status::EMPTY);
    assert!(cx.polyval(Bid64::ONE, &["sNaN".parse()?]).is_nan());
    assert!(cx.status().contains(Status::INVALID_OPERATION));
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn context_rounds_constants_but_keeps_unrounded_lead_for_fma() -> Result {
    use decimal::{Context, Decimal};
    let mut cx = Context::new(2)?;
    let lead = "1.234".parse::<Decimal>()?;
    assert_eq!(
        cx.polyval(&Decimal::ZERO, core::slice::from_ref(&lead)),
        "1.2".parse()?
    );
    assert!(cx.status().contains(Status::INEXACT));
    cx.clear_status();
    let (v, d) = cx.polyval_with_derivative(&Decimal::ONE, &[lead, "-1.23".parse()?]);
    assert_eq!(v, "0.004".parse()?);
    assert_eq!(d, "1.2".parse()?);
    assert!(cx.status().contains(Status::INEXACT));
    Ok(())
}

/// The degree must not decide whether a NaN argument is noticed.
#[test]
fn nan_arguments_of_constants() -> Result {
    for (s, flags) in [
        ("NaN7", Status::EMPTY),
        ("sNaN7", Status::INVALID_OPERATION),
    ] {
        for c in ["", "1", "0 1", "0 0 1"] {
            let context = format!("x={s} c=[{c}]");
            macro_rules! check {
                ($cx:expr, $t:ty, $x:expr) => {{
                    let c = c.split_whitespace().map(str::parse);
                    let c = c.collect::<core::result::Result<Vec<$t>, _>>()?;
                    let mut cx = $cx;
                    assert_eq!(cx.polyval($x, &c).to_string(), "NaN7", "{context}");
                    assert_eq!(cx.clear_status(), flags, "{context}");
                    let (v, d) = cx.polyval_with_derivative($x, &c);
                    assert_eq!(
                        (v.to_string(), d.to_string()),
                        ("NaN7".into(), "NaN7".into())
                    );
                    assert_eq!(cx.status(), flags, "{context}");
                }};
            }
            check!(InterchangeContext::default(), Bid64, s.parse::<Bid64>()?);
            check!(InterchangeContext::default(), Dpd64, s.parse::<Dpd64>()?);
            #[cfg(feature = "alloc")]
            check!(
                decimal::Context::DEFAULT,
                decimal::Decimal,
                &s.parse::<decimal::Decimal>()?
            );
        }
    }
    // A constant does not depend on an infinite argument.
    let mut cx = InterchangeContext::default();
    assert_eq!(cx.polyval(Bid64::INFINITY, &[Bid64::ONE]), Bid64::ONE);
    assert_eq!(cx.polyval(Bid64::INFINITY, &[]), Bid64::ZERO);
    assert_eq!(cx.status(), Status::EMPTY);
    Ok(())
}
