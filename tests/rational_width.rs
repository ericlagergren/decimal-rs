//! Exact width conversions and access to canonical binary components.

use decimal::{ConversionError, Fixed256, Rational32, Rational64, Rational128, Rational256};

#[test]
fn bounded_pairs() -> Result<(), ConversionError> {
    macro_rules! pairs {
        ($small:ty, $i:ty, $u:ty => $($large:ty),*) => {
            for x in [
                <$small>::ZERO,
                <$small>::ONE,
                <$small>::new(<$i>::MIN, <$u>::MAX)?,
                <$small>::new(<$i>::MAX, <$u>::MAX)?,
                <$small>::new(-14, 56)?,
                <$small>::from_integer(<$i>::MIN),
            ] {
                let (n, d) = x.into_parts();
                $(
                    let y = <$large>::from(x);
                    assert_eq!(y.numerator(), n.into());
                    assert_eq!(y.denominator(), d.into());
                    assert_eq!(<$small>::try_from(y), Ok(x));
                )*
                let wide = Rational256::from(x);
                let d = d as u128;
                assert_eq!(wide.numerator(), Fixed256::from_i128(n as i128));
                assert_eq!(wide.denominator(), [d as u64, (d >> 64) as u64, 0, 0]);
                assert_eq!(<$small>::try_from(wide), Ok(x));
            }
        };
    }
    pairs!(Rational32, i32, u32 => Rational64, Rational128);
    pairs!(Rational64, i64, u64 => Rational128);
    pairs!(Rational128, i128, u128 =>);
    Ok(())
}

#[test]
fn checked_narrowing() -> Result<(), ConversionError> {
    macro_rules! overflow {
        ($small:ty, $i:ty, $u:ty => $large:ty) => {
            for y in [
                <$large>::from_integer(<$i>::MAX as i128 + 1),
                <$large>::from_integer(<$i>::MIN as i128 - 1),
                <$large>::new(1, <$u>::MAX as u128 + 1)?,
            ] {
                assert_eq!(<$small>::try_from(y), Err(ConversionError::Range));
                assert_eq!(<$small>::try_from(y.widen()), Err(ConversionError::Range));
            }
        };
    }
    overflow!(Rational32, i32, u32 => Rational128);
    overflow!(Rational64, i64, u64 => Rational128);
    for x in [
        Rational64::from_integer(i64::from(i32::MAX) + 1),
        Rational64::from_integer(i64::from(i32::MIN) - 1),
        Rational64::new(1, u64::from(u32::MAX) + 1)?,
    ] {
        assert_eq!(Rational32::try_from(x), Err(ConversionError::Range));
    }
    for x in [
        Rational256::from_integer(Fixed256::from_raw([0, 1 << 63, 0, 0])),
        Rational256::from_integer(Fixed256::from_raw([
            u64::MAX,
            i64::MAX as u64,
            u64::MAX,
            u64::MAX,
        ])),
        Rational256::new(Fixed256::from_i128(1), [0, 0, 1, 0])?,
    ] {
        assert_eq!(Rational128::try_from(x), Err(ConversionError::Range));
    }
    // A wide input reduces before narrowing, even if the original denominator
    // and signed numerator would both exceed the destination range.
    let half = Rational256::new(Fixed256::from_raw([0, 0, 0, 1 << 62]), [0, 0, 0, 1 << 63])?;
    assert_eq!(Rational32::try_from(half), Rational32::new(1, 2));
    Ok(())
}

#[cfg(feature = "alloc")]
mod arbitrary {
    use decimal::{BigInt, BigUint, Rational};

    use super::{ConversionError, Fixed256, Rational32, Rational64, Rational128, Rational256};

    #[test]
    fn all_widths() -> Result<(), ConversionError> {
        macro_rules! pair {
            ($small:ty, $min:expr, $max:expr, $bits:literal) => {{
                let x = <$small>::new($min, $max)?;
                let y = Rational::from(x);
                let limit = BigInt::from(1) << ($bits - 1usize);
                let d = BigUint::from(1u8) << $bits;
                assert_eq!(y, Rational::from_ratio(-&limit, &d - 1u8)?);
                assert_eq!(<$small>::try_from(&y), Ok(x));
                assert_eq!(<$small>::try_from(y), Ok(x));
                assert_eq!(Rational::from(<$small>::ZERO), Rational::ZERO);
                for z in [
                    Rational::from_ratio(limit.clone(), 1u8.into())?,
                    Rational::from_ratio(-&limit - 1, 1u8.into())?,
                    Rational::from_ratio(1.into(), d)?,
                ] {
                    assert_eq!(<$small>::try_from(&z), Err(ConversionError::Range));
                    assert_eq!(<$small>::try_from(z), Err(ConversionError::Range));
                }
            }};
        }
        pair!(Rational32, i32::MIN, u32::MAX, 32usize);
        pair!(Rational64, i64::MIN, u64::MAX, 64usize);
        pair!(Rational128, i128::MIN, u128::MAX, 128usize);
        pair!(Rational256, Fixed256::MIN, [u64::MAX; 4], 256usize);
        Ok(())
    }

    #[test]
    fn component_views() -> Result<(), ConversionError> {
        for bits in [
            0usize, 63, 64, 127, 128, 191, 255, 256, 960, 1023, 1920, 2047, 4096,
        ] {
            let v = BigUint::from(1u8) << bits;
            for (a, b) in [
                (&v - 1u8, v.clone()),
                (v.clone(), &v + 1u8),
                (v.clone(), 1u8.into()),
                (1u8.into(), v.clone()),
            ] {
                for n in [BigInt::from(a.clone()), -BigInt::from(a.clone())] {
                    let x = Rational::from_ratio(n.clone(), b.clone())?;
                    assert_eq!(x.is_sign_negative(), n < BigInt::ZERO);
                    assert_eq!(x.numerator_limbs().len(), a.iter_u64_digits().len());
                    assert_eq!(x.denominator_limbs().len(), b.iter_u64_digits().len());
                    assert!(x.numerator_limbs().eq(a.iter_u64_digits()));
                    assert!(x.denominator_limbs().rev().eq(b.iter_u64_digits().rev()));
                    assert_eq!(x.into_parts(), (n, b.clone()));
                }
            }
        }
        Ok(())
    }
}
