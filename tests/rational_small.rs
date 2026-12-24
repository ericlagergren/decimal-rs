//! Compare all four operations to unrestricted integer cross products.
#![cfg(feature = "alloc")]

use decimal::{BigInt, BigUint, ConversionError, Rational};
use num_integer::Integer;

fn check(z: Rational, n: BigInt, d: BigUint) {
    let x = z.numerator();
    let y = z.denominator();
    assert_eq!(&x * BigInt::from(d), n * BigInt::from(y.clone()));
    assert_ne!(y, BigUint::ZERO);
    assert_eq!(x.magnitude().gcd(&y), BigUint::from(1u8));
    assert_eq!(Rational::from_ratio(x, y), Ok(z));
}

fn pair(x: &Rational, y: &Rational) {
    let (a, b, c, d) = (
        x.numerator(),
        x.denominator(),
        y.numerator(),
        y.denominator(),
    );
    let (l, r) = (&a * BigInt::from(d.clone()), &c * BigInt::from(b.clone()));
    check(x + y, &l + &r, &b * &d);
    check(x - y, &l - &r, &b * &d);
    check(x * y, &a * &c, &b * &d);
    if c == BigInt::ZERO {
        assert_eq!(x.checked_div(y), Err(ConversionError::DivisionByZero));
    } else {
        let q = x.checked_div(y).expect("nonzero divisor");
        check(q, if c < BigInt::ZERO { -l } else { l }, b * c.magnitude());
    }
    let mut z = x.clone();
    z += y;
    assert_eq!(z, x + y);
    z -= y;
    assert_eq!(z, *x);
    z *= y;
    assert_eq!(z, x * y);
}

#[test]
fn full_words_and_carry() -> Result<(), ConversionError> {
    let max = u64::MAX as u128;
    let x = Rational::new(max as i128, max - 1)?;
    let y = Rational::new((max - 1) as i128, max)?;
    assert_eq!((&x + &y).numerator().bits(), 129);
    let values = [
        x,
        y,
        Rational::new(-7, 30)?,
        Rational::new(11, 42)?,
        Rational::new(1, max)?,
        Rational::new(15, 14)?,
        Rational::ZERO,
        Rational::ONE,
    ];
    for a in &values {
        for b in &values {
            pair(a, b);
            pair(&(-a.clone()), b);
        }
    }
    Ok(())
}

#[test]
fn paired_tails_and_equal_odd_parts() -> Result<(), ConversionError> {
    for (a, b, c, d) in [
        (1, 3, 5, 7),
        (5, 17, 13, 15),
        (127, 128, 255, 256),
        (1 << 63, u64::MAX, 11, 9),
        (65537, 65536, 3, 65537 * 2),
        (u64::MAX - 4, u64::MAX, 9, 7),
    ] {
        pair(&Rational::new(a as i128, b.into())?, &Rational::new(c, d)?);
    }
    Ok(())
}

#[test]
fn two_word_magnitudes() -> Result<(), ConversionError> {
    let m = u128::MAX;
    let x = Rational::from_ratio(m.into(), (m - 1).into())?;
    let y = Rational::from_ratio((m - 1).into(), m.into())?;
    assert_eq!((&x + &y).numerator().bits(), 257);
    let values = [
        x,
        y,
        Rational::new(i128::MIN, m)?,
        Rational::new(i128::MAX, m - 3)?,
        Rational::new(17, (1 << 100) * 3)?,
        Rational::new(-5, (1 << 90) * 9)?,
        Rational::ZERO,
        Rational::ONE,
    ];
    for a in &values {
        for b in &values {
            pair(a, b);
            pair(&(-a.clone()), b);
        }
    }
    Ok(())
}
