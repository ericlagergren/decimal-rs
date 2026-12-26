//! First derivative and complex arithmetic, including cancellation and range limits.
use decimal::{Complex, ConversionError, Dpd128, Dual, d32, d64, d128, dec};

type Result = core::result::Result<(), ConversionError>;

#[test]
fn product_chain_and_quotient_rules() -> Result {
    let x = Dual::variable(dec!(3 as d128));
    let one = Dual::constant(d128::ONE);
    let p = x * x + x;
    assert_eq!(p, Dual::new(dec!(12 as d128), dec!(7 as d128)));
    assert_eq!(p / (x + one), x);
    let t = Dual::variable(d128::ONE);
    assert_eq!((t / (Dual::constant(x.value) * t)).derivative, d128::ZERO);
    assert_eq!(one - x, Dual::new(dec!(-2 as d128), -d128::ONE));
    assert_eq!(x * -one, -x);
    let y = Dual::new(dec!(4 as d128), dec!(8 as d128));
    assert_eq!(y.try_sqrt()?, Dual::new(dec!(2 as d128), dec!(2 as d128)));
    let z = Dual::new(d128::ZERO, dec!(5 as d128));
    assert_eq!(z.try_exp()?.try_ln()?, z);
    assert_eq!(z.try_sin()?, z);
    assert_eq!(z.try_cos()?, one);
    Ok(())
}

#[test]
fn fused_cancellation() {
    let large = d32::MAX;
    let x = Dual::new(large, large);
    let y = Dual::new(dec!(2 as d32), dec!(-2 as d32));
    assert!((x * y).value.is_infinite());
    assert_eq!((x * y).derivative, d32::ZERO);
    let z = Complex::new(large, large);
    assert_eq!((z * z).re, d32::ZERO);
}

#[test]
fn principal_branches() -> Result {
    let zero = Complex::new(d64::ZERO, d64::ZERO);
    let one = Complex::new(d64::ONE, d64::ZERO);
    let i = Complex::new(d64::ZERO, d64::ONE);
    assert_eq!(i * i, -one);
    assert_eq!(one / i, -i);
    assert_eq!((-one).try_sqrt()?, -i);
    assert_eq!(Complex::new(-d64::ONE, d64::ZERO).try_sqrt()?, i);
    assert!((-zero).try_sqrt()?.im.is_sign_negative());
    let z = Complex::new(dec!(3 as d64), dec!(4 as d64));
    assert_eq!(z.try_sqrt()?, Complex::new(dec!(2 as d64), d64::ONE));
    assert_eq!(z.try_abs()?, dec!(5 as d64));
    assert_eq!(
        z / z.conj(),
        Complex::new(dec!(-0.28 as d64), dec!(0.96 as d64))
    );
    assert_eq!(one.try_ln()?, zero);
    assert_eq!(zero.try_exp()?, one);
    assert_eq!(zero.try_sin()?, zero);
    assert_eq!(zero.try_cos()?, one);
    Ok(())
}

#[test]
fn extreme_exponents() -> Result {
    for x in [Dpd128::MAX, Dpd128::MIN_POSITIVE_SUBNORMAL] {
        let z = Complex::new(x, x);
        assert_eq!(z / z, Complex::new(Dpd128::ONE, Dpd128::ZERO));
        assert_eq!(z / z.conj(), Complex::new(Dpd128::ZERO, Dpd128::ONE));
        let t = z.try_sqrt()?;
        assert!(t.re.is_finite() && t.re > Dpd128::ZERO);
        assert!(t.im.is_finite() && t.im > Dpd128::ZERO);
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn exact_rational_pairs() -> Result {
    use decimal::Rational as R;
    let x = Dual::variable(R::new(1, 3)?);
    let y = x.clone() * x.clone();
    assert_eq!(y, Dual::new(R::new(1, 9)?, R::new(2, 3)?));
    assert_eq!(y.checked_div(&x)?, x);
    assert_eq!(
        y.checked_div(&Dual::variable(R::ZERO)),
        Err(ConversionError::DivisionByZero)
    );
    let z = Complex::new(R::ONE, R::ONE);
    let w = Complex::new(R::ONE, R::ZERO);
    assert_eq!(
        w.checked_div(&z)?,
        Complex::new(R::new(1, 2)?, R::new(-1, 2)?)
    );
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn decimal_pairs() -> Result {
    use decimal::Decimal as D;
    let x = Dual::variable(D::from(4));
    let y = x.clone() * x.clone();
    assert_eq!(y, Dual::new(D::from(16), D::from(8)));
    assert_eq!(y / x.clone(), x);
    let z = Complex::new(D::from(3), D::from(4));
    let t = z.try_sqrt()?;
    assert_eq!(t.clone() * t, z);
    Ok(())
}
