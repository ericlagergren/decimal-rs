//! Single rounding from arbitrary fractions to bounded representations.
#![cfg(feature = "alloc")]

use numkit::{
    BigUint, Compact64, Context, ConversionError, Decimal, DotNetDecimal, Dpd32, Dpd64, Dpd96,
    Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Rational, Rational128,
    Rounding, Scaled96, Scaled128, Scaled256, Status, d32, d64, d96, d128, d256,
};

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Floor,
    Rounding::Ceiling,
    Rounding::Up,
    Rounding::Down,
    Rounding::ZeroFiveUp,
];

#[test]
fn bounded_agreement() -> Result<(), ConversionError> {
    for (n, d) in [
        (0, 1),
        (10, 1),
        (-150, 1),
        (1, 3),
        (-1, 8),
        (1, 1000),
        (i128::MIN, u128::MAX),
        (1, u128::MAX),
        (i128::MAX, 1),
        (-34567, 625),
    ] {
        let native = Rational128::new(n, d)?.widen();
        let big = Rational::new(n, d)?;
        macro_rules! check {
            ($($ty:ty),+) => { $(
                for r in MODES {
                    let a = <$ty>::from_rational_round(native,r);
                    let b = <$ty>::from_big_rational_round(&big,r);
                    assert_eq!(a,b,"{} {big} {r:?}",stringify!($ty));
                    assert_eq!(a.map(|(x,_)|x.to_string()),b.map(|(x,_)|x.to_string()));
                }
                assert_eq!(<$ty>::from_rational_exact(native),<$ty>::from_big_rational_exact(&big));
            )+ };
        }
        check!(d32,d64,d96,d128,d256,Dpd32,Dpd64,Dpd96,Dpd128,Dpd256,
            Fixed32<2>,Fixed64<-2>,Fixed96<20>,Fixed128<0>,Fixed256<76>,Numeric<5,2>,
            Compact64,Scaled96,Scaled128,Scaled256,DotNetDecimal);
    }
    Ok(())
}

#[test]
fn sticky_bit_changes_the_last_cent() -> Result<(), ConversionError> {
    type Cents = Fixed64<2>;
    let tail = Rational::from_ratio(1.into(), BigUint::from(10u8).pow(500) * 3u8)?;
    let mid = Rational::new(249, 200)?;
    let above = &mid + &tail;
    let below = &mid - &tail;
    for (x, cents) in [(&below, 124), (&mid, 124), (&above, 125)] {
        let (v, f) = Cents::from_big_rational_round(x, Rounding::HalfEven)?;
        assert_eq!(v.raw(), cents);
        assert_eq!(f, Status::INEXACT | Status::ROUNDED);
        assert_eq!(
            Cents::from_big_rational_exact(x),
            Err(ConversionError::Inexact)
        );
    }
    assert_eq!(
        Numeric::<3, 2>::from_big_rational_round(&above, Rounding::HalfEven)?
            .0
            .to_string(),
        "1.25"
    );
    Ok(())
}

#[test]
fn extremes() -> Result<(), Box<dyn std::error::Error>> {
    for exp in [97, 150, 500] {
        let p = BigUint::from(10u8).pow(exp);
        let huge = Rational::from_ratio(p.clone().into(), 1u8.into())?;
        assert_eq!(
            d32::from_big_rational_exact(&huge),
            Err(ConversionError::Range)
        );
        assert_eq!(
            Fixed32::<0>::from_big_rational_round(&huge, Rounding::Down),
            Err(ConversionError::Range)
        );
        for q in [huge, Rational::from_ratio((-5).into(), p)?] {
            for r in MODES {
                let mut cx = Context::DECIMAL32.with_rounding(r);
                let expected = q.to_decimal(&mut cx);
                let (v, flags) = d32::from_big_rational_round(&q, r)?;
                assert_eq!(
                    Decimal::from(v).to_string(),
                    expected.to_string(),
                    "{q} {r:?}"
                );
                assert_eq!(flags, cx.status(), "{q} {r:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn full_width_carry_and_exact_storage() -> Result<(), ConversionError> {
    type I = Fixed256<0>;
    let min = I::MIN;
    let max = I::MAX;
    let top = Rational::from_ratio(((BigUint::from(1u8) << 255usize) - 1u8).into(), 1u8.into())?;
    let half = Rational::new(1, 2)?;
    let tail = Rational::from_ratio(1.into(), BigUint::from(10u8).pow(150))?;
    let tie = &top + &half;
    assert_eq!(I::from_big_rational_exact(&top)?, max);
    assert_eq!(I::from_big_rational_exact(&-(&top + &Rational::ONE))?, min);
    assert_eq!(
        I::from_big_rational_round(&tie, Rounding::HalfEven),
        Err(ConversionError::Range)
    );
    assert_eq!(
        I::from_big_rational_round(&(&tie - &tail), Rounding::HalfEven)?.0,
        max
    );
    assert_eq!(
        I::from_big_rational_round(&(&tie + &tail), Rounding::HalfDown),
        Err(ConversionError::Range)
    );
    let tiny = Rational::from_ratio(1.into(), BigUint::from(10u8).pow(500))?;
    assert_eq!(
        Fixed256::<500>::from_big_rational_exact(&tiny)?.raw(),
        [1, 0, 0, 0]
    );
    Ok(())
}

#[test]
fn very_large_components_match_integer_rounding() -> Result<(), ConversionError> {
    let ten = BigUint::from(10u8);
    let mut seed = 17u64;
    for k in [90, 410, 700] {
        for _ in 0..10 {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            let n = ten.pow(k) * seed + 1u8;
            let d = ten.pow(k) * (seed.rotate_left(13) | 1) + 3u8;
            let ratio = Rational::from_ratio(n.into(), d)?;
            for x in [ratio.clone(), -ratio] {
                for r in MODES {
                    let (v, flags) = Fixed256::<52>::from_big_rational_round(&x, r)?;
                    let (expected, status) = x.to_decimal_scale(52, r)?;
                    assert_eq!(Decimal::from(v), expected);
                    assert_eq!(flags, status);
                    let mut cx = Context::DECIMAL256.with_rounding(r);
                    let (v, flags) = Dpd256::from_big_rational_round(&x, r)?;
                    assert_eq!(
                        v.to_decimal().to_string(),
                        x.to_decimal(&mut cx).to_string()
                    );
                    assert_eq!(flags, cx.status());
                }
            }
        }
    }
    Ok(())
}
