//! Root enclosures and stopping conditions.
use decimal::{ConversionError, DecimalPolynomialRoot, Dpd64, Fixed32, Fixed64, RootStop, d64};
type Result = core::result::Result<(), Box<dyn std::error::Error>>;

#[test]
fn bracket_and_budget() -> Result {
    let c = [d64::ONE, d64::ZERO, "-2".parse()?];
    for n in [0, 1, 3, 10, 64] {
        let r = d64::try_polyroot(&c, d64::ONE, "2".parse()?, n)?;
        let lo = r.lower.to_ratio()?;
        let hi = r.upper.to_ratio()?;
        let two = decimal::Fixed256::from_i128(2);
        use decimal::Rounding::HalfEven;
        assert!(
            lo.0.checked_mul(lo.0, HalfEven)?
                < two.checked_mul(lo.1.checked_mul(lo.1, HalfEven)?, HalfEven)?
        );
        assert!(
            hi.0.checked_mul(hi.0, HalfEven)?
                > two.checked_mul(hi.1.checked_mul(hi.1, HalfEven)?, HalfEven)?
        );
        if n < 64 {
            assert_eq!((r.iterations, r.stop), (n, RootStop::Limit));
        } else {
            assert_ne!(r.stop, RootStop::Limit);
        }
    }
    Ok(())
}

#[test]
fn coarse_quantum_never_claims_a_false_root() -> Result {
    type F = Fixed32<1>;
    let c = [10, 0, -2].map(F::from_raw);
    let r = F::try_polyroot(&c, F::ZERO, F::from_raw(10), 32)?;
    // 0.5² - 0.2 rounds to zero, but the exact result is positive.
    assert_eq!(r.stop, RootStop::UncertainSign);
    assert_eq!((r.lower.raw(), r.upper.raw()), (0, 10));
    type Z = Fixed64<0>;
    let r = Z::try_polyroot(&[2, -1].map(Z::from_raw), Z::ZERO, Z::from_raw(1), 4)?;
    assert_eq!(r.stop, RootStop::Resolution);
    Ok(())
}

#[test]
fn endpoints_and_invalid_inputs() -> Result {
    type T = Dpd64;
    let (a, b) = (T::ZERO, T::ONE);
    let c = ["-2".parse()?, b];
    assert_eq!(T::try_polyroot(&c, a, b, 1)?.lower, "0.5".parse()?);
    assert_eq!(T::try_polyroot(&[b, a], a, b, 0)?.stop, RootStop::Exact);
    assert_eq!(
        T::try_polyroot(&[b, b], a, b, 1),
        Err(ConversionError::Invalid)
    );
    assert_eq!(T::try_polyroot(&[], a, b, 1), Err(ConversionError::Invalid));
    assert_eq!(T::try_polyroot(&c, b, a, 1), Err(ConversionError::Invalid));
    assert_eq!(
        T::try_polyroot(&[T::NAN], a, b, 1),
        Err(ConversionError::NonFinite)
    );
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn beyond_default_precision() -> Result {
    use decimal::Decimal;
    let lo = "1.00000000000000000001".parse()?;
    let hi = "1.00000000000000000003".parse()?;
    let r = Decimal::try_polyroot(
        &[Decimal::ONE, "-1.00000000000000000002".parse()?],
        lo,
        hi,
        1,
    )?;
    assert_eq!(r.stop, RootStop::Exact);
    assert_eq!(r.upper, "1.00000000000000000002".parse()?);
    Ok(())
}
