//! Terminating, repeating and out-of-range arbitrary-precision quotients.
#![cfg(feature = "alloc")]

use decimal::{BigUint, Context, Decimal, ExactDivisionError, MAX_EXPONENT, Status};

#[test]
fn exact_and_preferred_exponent() {
    for (left, right, expected) in [
        ("1", "8", "0.125"),
        ("-1.20", "2", "-0.60"),
        ("1.200", "-0.40", "-3.0"),
        ("-0.00", "2.0", "-0.0"),
        ("0.00", "-2", "-0.00"),
        ("3", "6", "0.5"),
        ("10000000000000001", "1", "10000000000000001"),
        (
            "1234567890123456789012345678901234567891",
            "1",
            "1234567890123456789012345678901234567891",
        ),
    ] {
        let x: Decimal = left.parse().unwrap();
        let y: Decimal = right.parse().unwrap();
        let q = x.checked_div_exact(&y).unwrap();
        assert_eq!(q.to_string(), expected);
        assert_eq!(&q * &y, x);
    }
    // The named exact operation does not change the operator's precision.
    let big: Decimal = "10000000000000001".parse().unwrap();
    assert_eq!(
        &big / &Decimal::ONE,
        Decimal::from(10_000_000_000_000_000i64)
    );
}

#[test]
fn distinct_failures() {
    let one = Decimal::ONE;
    let zero = Decimal::ZERO;
    for x in [Decimal::NAN, Decimal::INFINITY, "sNaN123".parse().unwrap()] {
        assert_eq!(
            x.checked_div_exact(&zero),
            Err(ExactDivisionError::NonFinite)
        );
        assert_eq!(
            zero.checked_div_exact(&x),
            Err(ExactDivisionError::NonFinite)
        );
    }
    for x in [&zero, &one] {
        assert_eq!(
            x.checked_div_exact(&zero),
            Err(ExactDivisionError::DivisionByZero)
        );
        assert_eq!(
            x.checked_div_exact(&-&zero),
            Err(ExactDivisionError::DivisionByZero)
        );
    }
    let third = Decimal::from(3);
    assert_eq!(
        one.checked_div_exact(&third),
        Err(ExactDivisionError::NonTerminating)
    );
    let mut ctx = Context::UNLIMITED;
    assert!(ctx.div(&one, &third).is_nan());
    assert_eq!(ctx.status(), Status::INVALID_OPERATION);

    let big = Decimal::from_parts(false, 1u8.into(), MAX_EXPONENT).unwrap();
    let small = Decimal::from_parts(false, 1u8.into(), Context::UNLIMITED.etiny()).unwrap();
    assert_eq!(
        big.checked_div_exact(&small),
        Err(ExactDivisionError::Limit)
    );
    assert_eq!(
        small.checked_div_exact(&big),
        Err(ExactDivisionError::Limit)
    );
    assert_eq!(small.checked_div_exact(&one).unwrap(), small);
    assert_eq!(big.checked_div_exact(&one).unwrap(), big);
}

#[test]
fn multiword_cancellation() {
    let factor = BigUint::from(3u8).pow(150);
    let x = Decimal::from(factor.clone());
    let y = Decimal::from(&factor * 5u8.pow(3) * BigUint::from(2u8).pow(512));
    let q = x.checked_div_exact(&y).unwrap();
    assert_eq!(q.coefficient(), BigUint::from(5u8).pow(509));
    assert_eq!(q.exponent(), -512);
    assert_eq!(&q * &y, x);
    assert_eq!(
        Decimal::ONE.checked_div_exact(&y),
        Err(ExactDivisionError::NonTerminating)
    );
}

#[test]
fn compare_with_long_division() {
    // For divisors up to 125, six fractional places suffice for every
    // terminating quotient (2^6 <= 125 < 2^7 and 5^3 = 125).
    for n in -24i64..=24 {
        for d in 1i64..=125 {
            let mut rem = n % d;
            for _ in 0..6 {
                rem = (10 * rem) % d;
            }
            let x = Decimal::from(n);
            let y = Decimal::from(d);
            let result = x.checked_div_exact(&y);
            if rem == 0 {
                assert_eq!(result.unwrap() * y, x);
            } else {
                assert_eq!(result, Err(ExactDivisionError::NonTerminating));
            }
        }
    }
}

#[test]
fn exact_at_smallest_exponent() {
    let e = Context::UNLIMITED.etiny();
    let ten: Decimal = "1E+1".parse().unwrap();
    let plain: Decimal = "10".parse().unwrap();
    let hundred = Decimal::from_parts(false, 1u8.into(), 2).unwrap();
    for neg in [false, true] {
        let x = Decimal::from_parts(neg, 100u8.into(), e).unwrap();
        // At Etiny both forms must give the same exact value. Above it,
        // their different ideal exponents give different representations.
        for (d, coeff) in [(&plain, 10u8), (&ten, 10u8), (&hundred, 1u8)] {
            let q = x.checked_div_exact(d).unwrap();
            assert_eq!(q.exponent(), e);
            assert_eq!(q, Decimal::from_parts(neg, coeff.into(), e).unwrap());
        }
        let above = Decimal::from_parts(neg, 100u8.into(), e + 1).unwrap();
        assert_eq!(above.checked_div_exact(&plain).unwrap().exponent(), e + 1);
        assert_eq!(above.checked_div_exact(&ten).unwrap().exponent(), e);
        let y = Decimal::from_parts(neg, 110u8.into(), e).unwrap();
        assert_eq!(
            y.checked_div_exact(&hundred),
            Err(ExactDivisionError::Limit)
        );
    }
}

#[test]
fn denominator_beyond_precision_limit() {
    let power = BigUint::from(1u8) << (decimal::MAX_PRECISION + 1);
    // Check the residual factor before applying the precision limit.
    assert_eq!(
        Decimal::ONE.checked_div_exact(&Decimal::from(&power * 3u8)),
        Err(ExactDivisionError::NonTerminating)
    );
    assert_eq!(
        Decimal::ONE.checked_div_exact(&Decimal::from(power)),
        Err(ExactDivisionError::Limit)
    );
}
