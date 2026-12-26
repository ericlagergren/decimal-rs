//! Ball enclosure and arbitrary-precision interval checks.

use decimal::{Ball, ConversionError, Fixed64, Interval, d32};

#[test]
fn symmetric_enclosures() -> Result<(), ConversionError> {
    let cents = Fixed64::<2>::from_raw;
    assert_eq!(
        Ball::new(cents(2), cents(-1)),
        Err(ConversionError::Invalid)
    );
    assert_eq!(
        Ball::new(d32::NAN, d32::ONE),
        Err(ConversionError::NonFinite)
    );
    assert_eq!(
        Ball::new(d32::ONE, d32::INFINITY),
        Err(ConversionError::NonFinite)
    );
    assert!(Ball::new(d32::ONE, -d32::ZERO)?.is_singleton());

    // A midpoint between cents needs a full cent of radius.
    let x = Interval::new(cents(1), cents(2))?;
    let ball = Ball::try_from_interval(x)?;
    assert_eq!(ball.into_parts(), (cents(2), cents(1)));
    assert!(ball.try_interval()?.encloses(x));

    let a = Ball::new(cents(-200), cents(50))?;
    let b = Ball::new(cents(300), cents(50))?;
    assert_eq!(a.try_add(b)?.into_parts(), (cents(100), cents(100)));
    assert_eq!(a.try_sub(b)?.into_parts(), (cents(-500), cents(100)));
    assert!(
        a.try_mul(b)?
            .try_interval()?
            .encloses(Interval::new(cents(-875), cents(-375))?)
    );
    assert!(
        a.try_div(b)?
            .try_interval()?
            .encloses(Interval::new(cents(-100), cents(-42))?)
    );
    assert_eq!(
        a.try_div(Ball::new(cents(1), cents(1))?),
        Err(ConversionError::DivisionByZero)
    );
    assert_eq!(a.try_sqrt(), Err(ConversionError::Invalid));
    let root = Ball::new(cents(200), cents(0))?.try_sqrt()?;
    assert!(
        root.try_interval()?
            .encloses(Interval::new(cents(141), cents(142))?)
    );
    Ok(())
}

#[test]
fn extremes() -> Result<(), ConversionError> {
    let max = d32::MAX;
    let whole = Interval::new(-max, max)?;
    assert_eq!(Ball::try_from_interval(whole)?.try_interval()?, whole);
    assert_eq!(
        Ball::new(max, max)?.try_interval(),
        Err(ConversionError::Range)
    );
    let x = Ball::new(d32::ONE, d32::MIN_POSITIVE_SUBNORMAL)?;
    let (lo, hi) = x.try_interval()?.bounds();
    assert!(lo < d32::ONE && hi > d32::ONE);
    Ok(())
}

#[cfg(feature = "alloc")]
mod big {
    use decimal::{Ball, Context, ConversionError, Decimal, Interval, Rational, Rounding, Status};

    type Test = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn directed_rounding() -> Test {
        let mut cx = Context::new(80)?.with_rounding(Rounding::Down);
        cx.raise(Status::OVERFLOW);
        let third = Interval::from_rational(&Rational::new(1, 3)?, &mut cx)?;
        let (lo, hi) = third.as_bounds();
        assert_eq!(lo.precision(), 80);
        assert_eq!(hi - lo, Decimal::new(1, 80));
        assert!(cx.status().contains(Status::OVERFLOW | Status::INEXACT));
        assert_eq!(cx.rounding, Rounding::Down);
        let three = Interval::singleton(Decimal::from(3))?;
        let one = Interval::singleton(Decimal::ONE)?;
        assert!(third.mul_with(&three, &mut cx)?.encloses(one.clone()));
        assert_eq!(one.div_with(&three, &mut cx)?, third);
        let root = three.sqrt_with(&mut cx)?;
        let (lo, hi) = root.as_bounds();
        assert!(lo * lo < Decimal::from(3));
        assert!(hi * hi > Decimal::from(3));
        assert_eq!(root.width_with(&mut cx)?, Decimal::new(1, 79));
        Ok(())
    }

    #[test]
    fn negative_bounds_and_domains() -> Test {
        let mut cx = Context::new(2)?;
        let a = Interval::new(Decimal::from(-3), Decimal::from(5))?;
        let b = Interval::new(Decimal::from(-7), Decimal::from(-2))?;
        assert_eq!(a.mul_with(&b, &mut cx)?.to_string(), "[-35, 21]");
        assert_eq!(a.add_with(&b, &mut cx)?.to_string(), "[-10, 3]");
        assert_eq!(a.sub_with(&b, &mut cx)?.to_string(), "[-1, 12]");
        assert_eq!(a.div_with(&b, &mut cx)?.to_string(), "[-2.5, 1.5]");
        assert_eq!(a.mul_add_with(&a, &b, &mut cx)?.to_string(), "[-22, 23]");
        assert_eq!(a.square_with(&mut cx)?.to_string(), "[0, 25]");
        assert_eq!(
            b.div_with(&a, &mut cx),
            Err(ConversionError::DivisionByZero)
        );
        assert_eq!(a.sqrt_with(&mut cx), Err(ConversionError::Invalid));
        assert_eq!(
            Interval::singleton(Decimal::NAN),
            Err(ConversionError::NonFinite)
        );
        let mut limited = cx.with_exponents(-2, 2)?;
        let large = Interval::singleton(Decimal::from(1000))?;
        assert_eq!(large.round_with(&mut limited), Err(ConversionError::Range));
        assert_eq!(
            Ball::from_interval_with(large, &mut limited),
            Err(ConversionError::Range)
        );
        let mut exact = Context::UNLIMITED;
        assert_eq!(
            Interval::from_rational(&Rational::new(1, 3)?, &mut exact),
            Err(ConversionError::Invalid)
        );
        assert!(exact.status().contains(Status::INVALID_OPERATION));
        let tiny = Interval::singleton(Decimal::new(-1, 7))?;
        assert_eq!(
            tiny.round_with(&mut limited)?.into_bounds(),
            (Decimal::new(-1, 3), Decimal::ZERO)
        );
        assert!(limited.status().contains(Status::UNDERFLOW));
        Ok(())
    }

    #[test]
    fn exact_midpoint_exponent_limits() -> Test {
        let mut cx = Context::UNLIMITED.with_exponents(-2, 2)?;
        let large = Interval::singleton(Decimal::from(1000))?;
        assert_eq!(
            Ball::from_interval_with(large, &mut cx),
            Err(ConversionError::Range)
        );
        assert!(cx.clear_status().contains(Status::OVERFLOW));

        let tiny = Decimal::new(1, 3);
        let ball = Ball::from_interval_with(Interval::singleton(tiny.clone())?, &mut cx)?;
        assert_eq!(ball.into_parts(), (tiny, Decimal::ZERO));
        assert_eq!(cx.status(), Status::SUBNORMAL);
        Ok(())
    }

    #[test]
    fn square_clamps_zero_bound() -> Test {
        let mut cx = Context::new(4)?.with_exponents(-2, 2)?.with_clamp(true);
        let input = Interval::new(Decimal::new(-10, 1), Decimal::new(10, 1))?;
        let (lo, hi) = input.square_with(&mut cx)?.into_bounds();
        assert_eq!(lo.exponent(), -1);
        assert_eq!((lo, hi), (Decimal::ZERO, Decimal::ONE));
        assert_eq!(cx.status(), Status::CLAMPED);
        Ok(())
    }

    #[test]
    fn midpoint_error() -> Test {
        let mut cx = Context::new(3)?.with_rounding(Rounding::Floor);
        let input = Interval::new(Decimal::ONE, Decimal::new(101, 2))?;
        let ball = Ball::from_interval_with(input.clone(), &mut cx)?;
        assert_eq!(ball.center(), &Decimal::ONE);
        assert_eq!(ball.radius(), &Decimal::new(1, 2));
        assert!(ball.interval_with(&mut cx)?.encloses(input));
        let two = Ball::new(Decimal::from(2), Decimal::ZERO)?;
        let root = two.sqrt_with(&mut cx)?;
        let square = root.mul_with(&root, &mut cx)?;
        assert!(square.interval_with(&mut cx)?.contains(Decimal::from(2)));
        let zero = two.sub_with(&two, &mut cx)?;
        assert_eq!(
            two.div_with(&zero, &mut cx),
            Err(ConversionError::DivisionByZero)
        );
        assert_eq!(two.add_with(&zero, &mut cx)?, two);
        assert_eq!(cx.rounding, Rounding::Floor);
        Ok(())
    }
}
