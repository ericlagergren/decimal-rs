//! Rational expansion lengths and direct rounding to a signed decimal scale.
#![cfg(feature = "alloc")]

use numkit::{
    BigUint, Context, ConversionError, Decimal, MAX_PRECISION, Rational, Rounding, Status,
};

#[test]
fn decimal_expansion() -> Result<(), ConversionError> {
    for (n, d, places, exact) in [
        (0, 1000, 0, true),
        (33, 11, 0, true),
        (1, 128, 7, true),
        (-3, 75, 2, true),
        (1, 7, 0, false),
        (1, 12, 2, false),
        (1, 350, 2, false),
    ] {
        let x = Rational::new(n, d)?;
        assert_eq!(x.decimal_places(), (places, exact));
        assert_eq!(x.is_terminating(), exact);
    }
    let d = BigUint::from(5u8).pow(257) << 200usize;
    let x = Rational::from_ratio(1.into(), d.clone())?;
    assert_eq!(x.decimal_places(), (257, true));
    let y = Rational::from_ratio(1.into(), d * 3u8)?;
    assert_eq!(y.decimal_places(), (257, false));
    Ok(())
}

#[test]
fn avoids_double_rounding() -> Result<(), ConversionError> {
    // 1.245 + 1/(3*10^100) is above the cent midpoint, even though a
    // 34-digit intermediate division loses the deciding tail.
    let tail = Rational::from_ratio(1.into(), BigUint::from(10u8).pow(100) * 3u8)?;
    let x = Rational::new(249, 200)? + tail;
    let mut cx = Context::DECIMAL128;
    let intermediate = x.to_decimal(&mut cx);
    assert_eq!(cx.quantize(&intermediate, 2), Decimal::new(124, 2));
    let (direct, flags) = x.to_decimal_scale(2, Rounding::HalfEven)?;
    assert_eq!(direct, Decimal::new(125, 2));
    assert_eq!(flags, Status::INEXACT | Status::ROUNDED);
    Ok(())
}

#[test]
fn signed_scales() -> Result<(), ConversionError> {
    for (n, d) in [
        (0i128, 1i128),
        (1, 3),
        (1, 8),
        (11, 20),
        (151, 3),
        (125, 1),
        (250, 1),
        (251, 1),
        (99995, 1000),
    ] {
        for n in [n, -n] {
            let x = Rational::new(n, d as u128)?;
            for scale in -3i32..=3 {
                let p = 10i128.pow(scale.unsigned_abs());
                let (a, b) = if scale < 0 { (n, d * p) } else { (n * p, d) };
                let q = a / b;
                let r = (a % b).abs();
                let flags = if r == 0 {
                    Status::EMPTY
                } else {
                    Status::INEXACT | Status::ROUNDED
                };
                for (mode, inc) in [
                    (Rounding::HalfEven, 2 * r > b || 2 * r == b && q % 2 != 0),
                    (Rounding::HalfUp, 2 * r >= b),
                    (Rounding::HalfDown, 2 * r > b),
                    (Rounding::HalfCeiling, 2 * r > b || 2 * r == b && n > 0),
                    (Rounding::HalfFloor, 2 * r > b || 2 * r == b && n < 0),
                    (Rounding::Down, false),
                    (Rounding::Up, true),
                    (Rounding::Ceiling, n > 0),
                    (Rounding::Floor, n < 0),
                    (Rounding::ZeroFiveUp, q % 5 == 0),
                ] {
                    let expected = if inc && r != 0 { q + n.signum() } else { q };
                    let (v, status) = x.to_decimal_scale(i64::from(scale), mode)?;
                    assert_eq!(v, Decimal::new(expected, scale), "{x} {scale} {mode:?}");
                    assert_eq!(v.scale(), i64::from(scale));
                    assert_eq!(v.is_sign_negative(), n < 0);
                    assert_eq!(status, flags);
                }
            }
        }
    }
    Ok(())
}

#[test]
fn limits() -> Result<(), ConversionError> {
    let limit = MAX_PRECISION as i64;
    for scale in [i64::MIN, -limit - 1, limit + 1, i64::MAX] {
        assert_eq!(
            Rational::ONE.to_decimal_scale(scale, Rounding::Up),
            Err(ConversionError::Range)
        );
    }
    assert_eq!(
        Rational::from_integer(10).to_decimal_scale(limit, Rounding::Down),
        Err(ConversionError::Range)
    );
    let (v, flags) = Rational::ONE.to_decimal_scale(-limit, Rounding::Ceiling)?;
    assert_eq!(v.mantissa(), Some(1));
    assert_eq!(v.scale(), -limit);
    assert_eq!(flags, Status::ROUNDED | Status::INEXACT);
    Ok(())
}
