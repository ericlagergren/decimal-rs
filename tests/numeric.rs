//! NUMERIC precision applies at every destination boundary.
use decimal::{
    ConversionError as Error, DecimalConvert, DecimalRound, ExactDot, ExactSum, Fixed256, Numeric,
    PostgresNumeric, Rounding::HalfEven, Scaled96,
};
type Money = Numeric<5, 2>;

#[test]
fn precision_after_rounding() -> Result<(), Error> {
    for sign in ["", "-"] {
        let x = format!("{sign}999.995").parse::<Scaled96>()?;
        assert_eq!(Money::try_from_rounded(&x, HalfEven), Err(Error::Range));
        assert_eq!(Money::try_from_exact(&x), Err(Error::Inexact));
        let y = format!("{sign}999.994").parse::<Scaled96>()?;
        let limit = if sign.is_empty() {
            Money::MAX
        } else {
            Money::MIN
        };
        assert_eq!(Money::try_from_rounded(&y, HalfEven)?, limit);
        assert_eq!(limit.try_round_to_int(HalfEven), Err(Error::Range));
        assert_eq!(limit.checked_add(limit), Err(Error::Range));
        assert_eq!(
            limit.checked_mul_add(Money::try_from(2)?, limit.checked_neg()?, HalfEven)?,
            limit
        );
    }
    assert_eq!(Money::MAX.to_string(), "999.99");
    assert_eq!(Money::from_i128(100000), Err(Error::Range));
    assert_eq!(Money::MIN.checked_neg()?, Money::MAX);
    assert_eq!("1000.00".parse::<Money>(), Err(Error::Range));
    let mut buf = [0; 48];
    let bytes = Fixed256::<2>::from_i128(100000).write_pg_numeric(&mut buf)?;
    assert_eq!(Money::from_pg_numeric(bytes), Err(Error::Range));
    Ok(())
}

#[test]
fn reductions_and_scale_changes() -> Result<(), Error> {
    let mut sum = ExactSum::<Money>::new();
    sum.push(Money::MAX)?;
    sum.push(Money::MAX)?;
    assert_eq!(sum.finish(), Err(Error::Range));
    let mut dot = ExactDot::<Money>::new();
    dot.add_product(Money::MAX, Money::MAX)?;
    dot.add_product(Money::MIN, Money::MAX)?;
    assert_eq!(dot.finish_round::<2>(HalfEven)?, Money::ZERO);
    let a = Money::try_from(100)?;
    assert_eq!(a.rescale_exact::<4>(), Err(Error::Range));
    assert_eq!(a.checked_mul_to::<2, 0>(a, HalfEven)?.to_string(), "10000");
    assert_eq!(Numeric::<2, -2>::MAX.to_string(), "9900");
    assert_eq!(Numeric::<2, 4>::MIN.to_string(), "-0.0099");
    assert_eq!(Numeric::<76, 0>::MAX.to_string(), "9".repeat(76));
    assert_eq!(
        Numeric::<76, 0>::from_raw(Fixed256::<0>::MIN.raw()),
        Err(Error::Range)
    );
    Ok(())
}

#[test]
fn precision_in_shared_operations() -> Result<(), Error> {
    const OVERFLOW: Result<Money, Error> =
        Money::MAX.checked_mul_add_mul(Money::MAX, Money::ZERO, Money::MAX, HalfEven);
    assert_eq!(OVERFLOW, Err(Error::Range));
    let cent = Money::from_i128(1)?;
    assert_eq!(Money::MAX.checked_div_int(cent), Err(Error::Range));
    assert_eq!(
        Money::MAX.split()?,
        (Money::try_from(999)?, Money::from_i128(99)?)
    );
    assert!(Money::MAX.fits_precision_scale(5, 2));
    assert!(!Money::MAX.fits_precision_scale(4, 2));
    Ok(())
}
