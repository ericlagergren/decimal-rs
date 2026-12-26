//! Full-width fixed-point boundary and differential tests.
use numkit::{
    ConversionError, DecimalArithmetic, DecimalConvert, Fixed64, Fixed256, Rounding, Scaled128,
    d128,
};

const MAX: &str = "57896044618658097711785492504343953926634992332820282019728792003956564819967";
const MIN: &str = "-57896044618658097711785492504343953926634992332820282019728792003956564819968";

#[test]
fn signed_words() -> Result<(), ConversionError> {
    type T = Fixed256<0>;
    let min: T = MIN.parse()?;
    let max: T = MAX.parse()?;
    assert_eq!(min.raw(), [0, 0, 0, 1 << 63]);
    assert_eq!(max.to_string(), MAX);
    assert_eq!(min.to_string(), MIN);
    assert_eq!(T::from_raw([u64::MAX; 4]), T::from_i128(-1));
    assert_eq!(min.try_abs(), Err(ConversionError::Range));
    assert_eq!(max.try_add(&T::from_i128(1)), Err(ConversionError::Range));
    assert_eq!(min.try_sub(&T::from_i128(1)), Err(ConversionError::Range));
    assert_eq!(min.checked_rem(T::from_i128(-1))?, T::default());
    assert_eq!(
        max.try_div(&T::default()),
        Err(ConversionError::DivisionByZero)
    );
    assert_eq!(min.try_div(&T::from_i128(-1)), Err(ConversionError::Range));
    assert!(min < T::from_i128(-1) && T::from_i128(-1) < T::default() && T::default() < max);
    assert_eq!(min.try_mul_add(&T::from_i128(-1), &min)?, T::default());
    assert_eq!(max.try_mul_add(&T::from_i128(2), &max.try_neg()?)?, max);
    assert_eq!(max.try_hypot(&max), Err(ConversionError::Range));
    assert_eq!(max.try_hypot(&T::default())?, max);
    assert_eq!(max.try_div(&max)?, T::from_i128(1));
    assert_eq!(max.try_mul(&max), Err(ConversionError::Range));
    Ok(())
}

#[test]
fn wide_rounding() -> Result<(), ConversionError> {
    type T = Fixed256<76>;
    let one: T = "1".parse()?;
    let tiny = T::from_i128(1);
    let a = one.try_add(&tiny)?;
    let b = one.try_sub(&tiny)?;
    let neg = one.try_neg()?;
    assert_eq!(a.try_mul_add(&b, &neg)?, T::default());
    assert_eq!(a.checked_mul_add(b, neg, Rounding::Floor)?, tiny.try_neg()?);
    assert_eq!(a.checked_mul_add(b, neg, Rounding::Ceiling)?, T::default());
    assert_eq!(a.try_sqrt()?, one);
    assert_eq!(
        one.try_div(&"3".parse()?)?.to_string(),
        format!("0.{}", "3".repeat(76))
    );
    assert_eq!(
        one.try_add(&one)?.try_sqrt()?.to_string(),
        "1.4142135623730950488016887242096980785696718753769480731766797379907324784621"
    );
    assert_eq!(
        T::try_pi()?.to_string(),
        "3.1415926535897932384626433832795028841971693993751058209749445923078164062862"
    );
    assert_eq!(T::try_from_exact(&d128::ONE)?, one);
    assert_eq!(d128::try_from_exact(&one)?, d128::ONE);
    assert_eq!(Fixed64::<2>::try_from_exact(&one)?.raw(), 100);
    assert_eq!(Scaled128::try_from_exact(&one)?, Scaled128::new(1, 0));
    assert_eq!(
        Fixed64::<2>::try_from_exact(&a),
        Err(ConversionError::Inexact)
    );
    assert_eq!(format!("{a:.2}"), "1.00");
    assert_eq!(a.to_string().parse(), Ok(a));
    Ok(())
}

#[test]
fn extreme_scales() -> Result<(), ConversionError> {
    let x = Fixed256::<{ i16::MIN }>::from_i128(1);
    assert_eq!(x.try_div(&x)?, Fixed256::default());
    assert_eq!(x.checked_div(x, Rounding::Up)?, x);
    assert_eq!(x.try_mul(&x), Err(ConversionError::Range));
    let y = Fixed256::<{ i16::MAX }>::from_i128(1);
    assert_eq!(y.try_div(&y), Err(ConversionError::Range));
    assert_eq!(y.try_mul(&y)?, Fixed256::default());
    assert_eq!(y.checked_mul(y, Rounding::Ceiling)?, y);
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn full_precision_conversion() -> Result<(), ConversionError> {
    use numkit::Decimal;
    let min: Fixed256<0> = MIN.parse()?;
    assert_eq!(Fixed256::<0>::try_from(&Decimal::from(min))?, min);
    let tie: Decimal = format!("{MAX}.5").parse().unwrap();
    assert_eq!(
        Fixed256::<0>::round_from(&tie, Rounding::HalfEven),
        Err(ConversionError::Range)
    );
    let below: Decimal = format!("{MAX}.4999999999999999999").parse().unwrap();
    assert_eq!(
        Fixed256::<0>::round_from(&below, Rounding::HalfEven)?.to_string(),
        MAX
    );
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn rational_oracle() {
    use num_traits::{Signed, Zero};
    use numkit::BigInt;

    // Decode the public words independently. All expected results use exact
    // signed integer fractions, including the fused addend.
    fn big<const S: i16>(x: Fixed256<S>) -> BigInt {
        let bytes = x.raw().map(u64::to_le_bytes);
        BigInt::from_signed_bytes_le(bytes.as_flattened())
    }

    fn rounded(n: BigInt, d: BigInt, mode: Rounding) -> Result<BigInt, ConversionError> {
        let q = &n / &d;
        let rem = (&n % &d).abs();
        let neg = n.is_negative() != d.is_negative();
        let twice = &rem * 2u8;
        let den = d.abs();
        let inc = !rem.is_zero()
            && match mode {
                Rounding::Down => false,
                Rounding::Up => true,
                Rounding::Ceiling => !neg,
                Rounding::Floor => neg,
                Rounding::HalfEven => twice > den || (twice == den && q.bit(0)),
                Rounding::HalfUp => twice >= den,
                Rounding::HalfDown => twice > den,
                Rounding::HalfCeiling => twice > den || (twice == den && !neg),
                Rounding::HalfFloor => twice > den || (twice == den && neg),
                Rounding::ZeroFiveUp => (&q % 5u8).is_zero(),
            };
        let z = if inc { q + if neg { -1 } else { 1 } } else { q };
        if z.to_signed_bytes_le().len() > 32 {
            Err(ConversionError::Range)
        } else {
            Ok(z)
        }
    }

    fn check<const S: i16>() {
        let mut seed = 0x6a09e667f3bcc909u64;
        let mut next = || {
            Fixed256::<S>::from_raw(core::array::from_fn(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed
            }))
        };
        let up = BigInt::from(10).pow(S.max(0) as u32);
        let down = BigInt::from(10).pow(u32::from(S.min(0).unsigned_abs()));
        for mode in [
            Rounding::HalfEven,
            Rounding::HalfUp,
            Rounding::HalfDown,
            Rounding::HalfCeiling,
            Rounding::HalfFloor,
            Rounding::Up,
            Rounding::Down,
            Rounding::Floor,
            Rounding::Ceiling,
            Rounding::ZeroFiveUp,
        ] {
            for _ in 0..32 {
                let (x, y, z) = (next(), next(), next());
                let (a, b, c) = (big(x), big(y), big(z));
                let product = &a * &b * &down;
                assert_eq!(
                    x.checked_mul(y, mode).map(big),
                    rounded(product.clone(), up.clone(), mode)
                );
                assert_eq!(
                    x.checked_mul_add(y, z, mode).map(big),
                    rounded(product + &c * &up, up.clone(), mode)
                );
                assert_eq!(
                    x.checked_div(y, mode).map(big),
                    rounded(&a * &up, &b * &down, mode)
                );
                assert_eq!(x.checked_rem(y).map(big), Ok(&a % &b));
                assert_eq!(x.to_string().parse(), Ok(x));
            }
        }
    }
    check::<-3>();
    check::<0>();
    check::<38>();
    check::<76>();
    check::<77>();
    check::<155>();
}

/// Reference values evaluated independently with 180 decimal digits.
#[test]
fn tiny_angles_and_large_ratios() -> Result<(), ConversionError> {
    let a: Fixed256<116> = "0.00000000000000000000000000000000000000012345678901234567890123456789012345678901234567890123456789012345678901234567".parse()?;
    assert_eq!(
        a.try_sin()?.to_string(),
        "0.00000000000000000000000000000000000000012345678901234567890123456789012345678901234567890123456789012345678901234567"
    );
    assert_eq!(
        a.try_atan()?.to_string(),
        "0.00000000000000000000000000000000000000012345678901234567890123456789012345678901234567890123456789012345678901234567"
    );
    assert_eq!(
        a.try_asin()?.to_string(),
        "0.00000000000000000000000000000000000000012345678901234567890123456789012345678901234567890123456789012345678901234567"
    );
    let one: Fixed256<76> = "1".parse()?;
    let tiny: Fixed256<76> = "1e-60".parse()?;
    assert_eq!(
        one.try_atan2(&tiny)?.to_string(),
        "1.5707963267948966192313216916397514420985846996875529104874712961539082031431"
    );
    Ok(())
}

/// atan(t) differs from t by less than t³/3. At t = 10^-60 the
/// difference is below half a unit even at scale 136.
#[test]
fn tiny_exact_ratios_preserve_the_destination_scale() -> Result<(), ConversionError> {
    fn check<const S: i16>() -> Result<(), ConversionError> {
        let x = "1e-60".parse::<Fixed256<S>>()?;
        let y = "1e-120".parse::<Fixed256<S>>()?;
        assert_eq!(y.try_atan2(&x)?, x);
        assert_eq!(y.try_neg()?.try_atan2(&x)?, x.try_neg()?);
        Ok(())
    }
    check::<120>()?;
    check::<136>()?;

    // A ratio exactly halfway between 1 and 2 units rounds toward 1.
    type T = Fixed256<60>;
    let two: T = "2".parse()?;
    assert_eq!(T::from_i128(3).try_atan2(&two)?, T::from_i128(1));
    Ok(())
}

/// Preserve the input quantum whenever it fits in the destination.
#[test]
fn exact_interchange_quantum() -> Result<(), ConversionError> {
    use numkit::{Bid64, Dpd128};

    for text in ["0.00", "1.20", "-20.00"] {
        let x = text.parse::<Fixed256<2>>()?;
        assert_eq!(Bid64::try_from_exact(&x)?.to_string(), text);
        assert_eq!(Dpd128::try_from_exact(&x)?.to_string(), text);
    }
    let one = "1".parse::<Fixed256<76>>()?;
    assert_eq!(
        Dpd128::try_from_exact(&one)?.to_string(),
        format!("1.{}", "0".repeat(33))
    );
    Ok(())
}
