//! Borrowed polynomial and exact quadratic arithmetic regressions.

use decimal::{ConversionError, Fixed64, Polynomial, RootStop};

#[test]
fn polynomial_view() -> Result<(), ConversionError> {
    type F = Fixed64<2>;
    let c = [0, 100, 0, -400].map(F::from_raw);
    let p = Polynomial::new(&c);
    assert_eq!(p.coefficients(), c);
    assert_eq!(p.degree(), Some(2));
    let two = F::from_raw(200);
    assert_eq!(
        p.evaluate_with_derivative(&two)?,
        (F::ZERO, F::from_raw(400))
    );
    let r = p.root(F::ZERO, F::from_raw(400), 4)?;
    assert_eq!((r.lower, r.upper, r.stop), (two, two, RootStop::Exact));
    for c in [&[][..], &[F::ZERO, F::ZERO][..]] {
        let zero = Polynomial::new(c);
        assert_eq!(zero.degree(), None);
        assert_eq!(zero.evaluate(&two)?, F::ZERO);
    }
    Ok(())
}

#[cfg(feature = "alloc")]
mod surds {
    use decimal::{Context, ConversionError, Decimal, QuadraticSurd as Q, Rational as R};

    #[test]
    fn rational_results_have_canonical_signs() -> Result<(), ConversionError> {
        let one = Q::from(R::ONE);
        let zero = Q::from(R::ZERO);
        let minus = Q::from(-R::ONE);
        assert_eq!(one.checked_sub(&one)?, zero);
        assert_eq!(minus.checked_mul(&one)?, minus);
        assert_eq!(one.checked_div(&minus)?, minus);
        let x = Q::sqrt(R::from_integer(2))?;
        assert_eq!(x.checked_sub(&x)?, zero);
        assert_eq!(x.checked_mul(&zero)?, zero);
        Ok(())
    }

    #[test]
    fn canonical_form() -> Result<(), ConversionError> {
        let two = R::from_integer(2);
        let x = Q::sqrt(two.clone())?;
        let y = Q::sqrt(R::from_integer(8))?;
        assert_eq!(x.checked_add(&x)?, y);
        assert_eq!(Q::new(R::ZERO, two.clone(), two.clone())?, y);
        assert_eq!(y.checked_sub(&x)?, x);
        assert_eq!(y.checked_div(&x)?, Q::from(two));
        assert_eq!(Q::sqrt(R::new(4, 9)?)?.as_rational(), Some(&R::new(2, 3)?));
        assert_eq!(Q::sqrt(-R::ONE), Err(ConversionError::Invalid));
        assert_eq!(
            x.checked_div(&Q::from(R::ZERO)),
            Err(ConversionError::DivisionByZero)
        );
        Ok(())
    }

    #[test]
    fn arithmetic_and_fields() -> Result<(), ConversionError> {
        let x = Q::new(R::ONE, -R::ONE, R::from_integer(2))?;
        let y = x.clone().conjugate();
        assert_eq!(x.checked_mul(&y)?, Q::from(-R::ONE));
        assert_eq!(Q::from(R::ONE).checked_div(&x)?, -y);
        let r = Q::sqrt(R::from_integer(3))?;
        let s = Q::sqrt(R::from_integer(2))?;
        assert_eq!(r.checked_mul(&s)?, Q::sqrt(R::from_integer(6))?);
        assert_eq!(r.checked_add(&s), Err(ConversionError::Inexact));
        assert_eq!(x.checked_mul(&r), Err(ConversionError::Inexact));
        let mut cx = Context::DECIMAL32;
        let (lo, hi) = x.enclose(&mut cx)?.into_bounds();
        assert_eq!(
            (lo, hi),
            (Decimal::new(-414214, 6), Decimal::new(-414213, 6))
        );
        Ok(())
    }
}
