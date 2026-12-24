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

#[test]
fn four_word_signed_and_mixed() -> Result<(), ConversionError> {
    let m = (BigUint::from(1u8) << 256usize) - 1u8;
    let x = Rational::from_ratio(m.clone().into(), &m - 1u8)?;
    let y = Rational::from_ratio((&m - 1u8).into(), m.clone())?;
    assert_eq!((&x + &y).numerator().bits(), 513);
    let values = [
        x,
        y,
        Rational::from_ratio(3.into(), m.clone() - 2u8)?,
        Rational::from_ratio(m.into(), 7u8.into())?,
        Rational::new(-5, 1 << 127)?,
        Rational::ZERO,
        Rational::ONE,
    ];
    for a in &values {
        for b in &values {
            pair(a, b);
            pair(&(-a.clone()), b);
            assert_eq!(
                a.cmp(b),
                (a.numerator() * BigInt::from(b.denominator()))
                    .cmp(&(b.numerator() * BigInt::from(a.denominator())))
            );
        }
    }
    Ok(())
}

#[test]
fn four_word_independent() -> Result<(), ConversionError> {
    let mut seed = 123456789u128;
    let mut next = || {
        seed = seed
            .wrapping_mul(0x2360ed051fc65da44385df649fccf645)
            .wrapping_add(1);
        BigUint::from(seed)
    };
    for bits in [129, 160, 191, 192, 193, 224, 255, 256] {
        for _ in 0..16 {
            let mut fraction = || {
                let a = (next() << (bits - 128usize)) + next();
                let b = (next() << (bits - 128usize)) + next() + 1u8;
                Rational::from_ratio(a.into(), b)
            };
            let (x, y) = (fraction()?, fraction()?);
            pair(&x, &y);
        }
    }
    Ok(())
}

#[test]
fn word_cancellation_and_wide_parse() -> Result<(), ConversionError> {
    use decimal::Rational256;
    let a = (BigUint::from(1u8) << 191usize) + 1u8;
    let b = (BigUint::from(1u8) << 192usize) + 1u8;
    for g in [2, 3, 15, 105, 1u64 << 63, u64::MAX - 1, u64::MAX] {
        let x = Rational::from_ratio(1u8.into(), &a * g)?;
        let y = Rational::from_ratio(1u8.into(), &b * g)?;
        pair(&x, &y);
        pair(&x, &y.checked_recip()?);
        pair(&x, &x);
        // The parser accepts 512 bits before checking the reduced width.
        let n = (BigUint::from(1u8) << 254usize) + 1u8;
        let d = &n + 1u8;
        assert_eq!(
            format!("{}/{}", &n * g, &d * g).parse::<Rational256>()?,
            format!("{n}/{d}").parse::<Rational256>()?
        );
    }
    Ok(())
}
