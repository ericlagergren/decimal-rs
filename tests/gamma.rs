//! Gamma recurrence, independent MPFR samples and poles.
use decimal::{DecimalSpecial, Dpd128, Fixed64, d64, d256};

type Result = core::result::Result<(), Box<dyn std::error::Error>>;

#[test]
fn reference_values() -> Result {
    for line in include_str!("gamma.txt").lines() {
        let (s, t) = line.split_once(' ').ok_or("row")?;
        macro_rules! check {
            ($t:ty) => {{
                let x = s.parse::<$t>()?;
                assert_eq!(x.try_gamma()?, t.parse::<$t>()?, "gamma({s})");
            }};
        }
        check!(d64);
        check!(Dpd128);
        check!(d256);
        #[cfg(feature = "alloc")]
        {
            use decimal::{Context, Decimal};
            let x = s.parse::<Decimal>()?;
            for p in [7, 34, 100] {
                let mut cx = Context::new(p)?;
                assert_eq!(cx.gamma(&x), cx.round(&t.parse()?), "gamma({s}) at {p}");
            }
        }
    }
    Ok(())
}
#[test]
fn boundaries() -> Result {
    assert_eq!(d64::ZERO.try_gamma()?, d64::INFINITY);
    assert_eq!((-d64::ZERO).try_gamma()?, -d64::INFINITY);
    assert_eq!(d64::INFINITY.try_gamma()?, d64::INFINITY);
    for s in ["-1", "-99", "-1e300", "-Infinity", "sNaN"] {
        assert!(s.parse::<d64>()?.try_gamma()?.is_nan());
    }
    assert_eq!("1e-300".parse::<d64>()?.try_gamma()?, "1e300".parse()?);
    assert_eq!("-1e-300".parse::<d64>()?.try_gamma()?, "-1e300".parse()?);
    assert_eq!("1e100".parse::<d64>()?.try_gamma()?, d64::INFINITY);
    assert!(
        "-1000000000.5"
            .parse::<d64>()?
            .try_gamma()?
            .is_sign_negative()
    );
    assert_eq!(
        Fixed64::<8>::from_raw(50_000_000).try_gamma()?.raw(),
        177_245_385
    );
    assert_eq!(Fixed64::<0>::from_raw(10).try_gamma()?.raw(), 362_880);
    Ok(())
}
#[cfg(feature = "alloc")]
#[test]
fn flags() -> Result {
    use decimal::{Context, Decimal, Status};
    let mut cx = Context::UNLIMITED;
    assert_eq!(
        cx.gamma(&Decimal::from(21)),
        Decimal::from(2_432_902_008_176_640_000u64)
    );
    assert_eq!(cx.status(), Status::EMPTY);
    assert!(cx.gamma(&Decimal::from(-3)).is_nan());
    assert_eq!(cx.clear_status(), Status::INVALID_OPERATION);
    assert!(cx.gamma(&Decimal::ZERO).is_infinite());
    assert_eq!(cx.clear_status(), Status::DIVISION_BY_ZERO);
    assert!(cx.gamma(&Decimal::new(5, 1)).is_nan());
    assert_eq!(cx.clear_status(), Status::INSUFFICIENT_STORAGE);
    Ok(())
}
