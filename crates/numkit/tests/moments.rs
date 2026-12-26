//! Centered moments tested against pair differences and large translations.
use core::{fmt::Debug, str::FromStr};

use numkit::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalMath, DotNetDecimal,
    Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256,
    InterchangeContext, Numeric,
    Population::{Entire, Sample},
    Rounding, Scaled96, Scaled128, Scaled256, Status,
};

type Test = Result<(), Box<dyn std::error::Error>>;

fn check<T: DecimalMath + Debug + FromStr<Err: std::error::Error + 'static>>() -> Test {
    let x = ["-3".parse::<T>()?, "1".parse()?];
    let y = ["4".parse::<T>()?, "-2".parse()?];
    assert_eq!(T::try_variance_exact(&x, Entire)?, "4".parse()?);
    assert_eq!(T::try_std_dev_exact(&x, Entire)?, "2".parse()?);
    assert_eq!(
        T::try_std_dev_exact(&x, Sample),
        Err(ConversionError::Inexact)
    );
    assert_eq!(T::try_variance(&x, Sample)?, "8".parse()?);
    assert_eq!(T::try_covariance_exact(&x, &y, Sample)?, "-12".parse()?);
    assert_eq!(T::try_covariance(&y, &x, Entire)?, "-6".parse()?);
    assert_eq!(T::try_variance(&[], Entire), Err(ConversionError::Invalid));
    assert_eq!(
        T::try_variance(&x[..1], Sample),
        Err(ConversionError::Invalid)
    );
    assert_eq!(T::try_variance(&x[..1], Entire)?, "0".parse()?);
    assert_eq!(
        T::try_covariance(&x, &y[..1], Entire),
        Err(ConversionError::Invalid)
    );
    Ok(())
}

#[test]
fn every_format() -> Test {
    check::<Fixed32<2>>()?;
    check::<Fixed64<2>>()?;
    check::<Fixed96<2>>()?;
    check::<Fixed128<2>>()?;
    check::<Fixed256<2>>()?;
    check::<Numeric<6, 2>>()?;
    check::<Scaled96>()?;
    check::<Scaled128>()?;
    check::<Scaled256>()?;
    check::<Compact64>()?;
    check::<DotNetDecimal>()?;
    check::<Bid32>()?;
    check::<Bid64>()?;
    check::<Bid96>()?;
    check::<Bid128>()?;
    check::<Bid256>()?;
    check::<Dpd32>()?;
    check::<Dpd64>()?;
    check::<Dpd96>()?;
    check::<Dpd128>()?;
    check::<Dpd256>()?;
    #[cfg(feature = "alloc")]
    check::<numkit::Decimal>()?;
    Ok(())
}

#[test]
fn translated_extremes_and_const() {
    type T = Fixed128<0>;
    const INPUT: [T; 2] = [T::MAX, T::from_raw(i128::MAX - 2)];
    const V: Result<T, ConversionError> = T::variance_exact(&INPUT, Entire);
    const C: Result<T, ConversionError> =
        T::covariance_exact(&INPUT, &[INPUT[1], INPUT[0]], Sample);
    assert_eq!(V, Ok(T::from_raw(1)));
    assert_eq!(C, Ok(T::from_raw(-2)));
    type W = Fixed256<0>;
    let x = [W::MIN, W::MIN.checked_add(W::from_i128(2)).unwrap()];
    assert_eq!(W::variance_exact(&x, Entire), Ok(W::from_i128(1)));
    assert_eq!(
        W::variance(&[W::MAX, W::MIN], Sample),
        Err(ConversionError::Range)
    );
    type K = Fixed64<-1>;
    assert_eq!(
        K::variance_exact(&[K::from_raw(1), K::from_raw(3)], Entire),
        Ok(K::from_raw(10))
    );
}

#[test]
fn cancellations_across_windows_and_flags() -> Test {
    let xs = [
        "1e4000".parse::<Bid128>()?,
        "1".parse()?,
        "1e-4000".parse()?,
    ];
    let y = [Bid128::ONE, Bid128::ONE, Bid128::ONE];
    assert!(Bid128::covariance_exact(&xs, &y, Entire)?.is_zero());
    let xs = [Bid128::MAX, Bid128::MAX];
    assert!(Bid128::variance_exact(&xs, Entire)?.is_zero());
    assert_eq!(
        Bid128::variance(&[Bid128::INFINITY], Entire),
        Err(ConversionError::NonFinite)
    );
    let mut cx = InterchangeContext::default();
    let x = [Bid32::ZERO, Bid32::ONE, Bid32::ZERO];
    assert_eq!(cx.variance(&x, Entire)?, "0.2222222".parse()?);
    assert!(cx.status().contains(Status::INEXACT));
    assert_eq!(
        Bid32::variance_exact(&x, Entire),
        Err(ConversionError::Inexact)
    );
    let a = Scaled128::new(1, i32::MIN);
    let b = Scaled128::new(1, i32::MAX);
    assert_eq!(
        Scaled128::covariance_exact(&[a, b], &[a, a], Sample)?,
        Scaled128::ZERO
    );
    Ok(())
}

#[test]
fn pair_difference_oracle() {
    type T = Fixed64<0>;
    for n in 2..=15 {
        let x: Vec<_> = (0..n).map(|i| T::from_raw(i * 7 % 19 - 11)).collect();
        let y: Vec<_> = (0..n).map(|i| T::from_raw(i * i % 23 - 5)).collect();
        let mut num = 0;
        for (i, (a, b)) in x.iter().zip(&y).enumerate() {
            for (c, d) in x[..i].iter().zip(&y) {
                num += (a.raw() - c.raw()) * (b.raw() - d.raw());
            }
        }
        for (p, den) in [(Entire, n * n), (Sample, n * (n - 1))] {
            for mode in [
                Rounding::Down,
                Rounding::Up,
                Rounding::HalfEven,
                Rounding::HalfUp,
                Rounding::HalfDown,
                Rounding::HalfCeiling,
                Rounding::HalfFloor,
                Rounding::Ceiling,
                Rounding::Floor,
                Rounding::ZeroFiveUp,
            ] {
                let (value, status) = T::covariance_round(&x, &y, p, mode).unwrap();
                assert_eq!(
                    value,
                    T::from_raw(num)
                        .checked_div(T::from_raw(den), mode)
                        .unwrap()
                );
                assert_eq!(status.contains(Status::INEXACT), num % den != 0);
            }
        }
    }
}

#[cfg(feature = "alloc")]
#[test]
fn arbitrary_context() -> Test {
    use numkit::{Context, Decimal};
    let a: Decimal = "1000000000000000000000000000000000000000001".parse()?;
    let b: Decimal = "1000000000000000000000000000000000000000003".parse()?;
    let xs = [a.clone(), a, b];
    assert_eq!(
        Decimal::variance_exact(&xs, Entire),
        Err(ConversionError::Inexact)
    );
    let mut cx = Context::new(5)?.with_rounding(Rounding::Floor);
    assert_eq!(cx.variance(&xs, Entire)?, "0.88888".parse()?);
    assert!(cx.status().contains(Status::INEXACT));
    Ok(())
}

#[test]
fn root_before_destination_rounding() -> Test {
    type T = Fixed64<2>;
    const CENTS: [T; 2] = [T::ZERO, T::from_raw(2)];
    const ROOT: Result<T, ConversionError> = T::std_dev_exact(&CENTS, Entire);
    assert_eq!(T::variance(&CENTS, Entire)?, T::ZERO);
    assert_eq!(ROOT?, T::from_raw(1));
    let mid = [T::ZERO, T::from_raw(5)];
    assert_eq!(T::std_dev(&mid, Entire)?.raw(), 2);
    let (up, flags) = T::std_dev_round(&mid, Entire, Rounding::HalfUp)?;
    assert_eq!(up.raw(), 3);
    assert!(flags.contains(Status::INEXACT | Status::ROUNDED));
    assert_eq!(
        T::std_dev_exact(&mid, Entire),
        Err(ConversionError::Inexact)
    );
    let large = [T::from_raw(-i64::MAX), T::MAX];
    assert_eq!(T::variance(&large, Entire), Err(ConversionError::Range));
    assert_eq!(T::std_dev_exact(&large, Entire)?, T::MAX);
    let wide = [Bid128::MAX, Bid128::MAX.with_sign(true)];
    assert_eq!(Bid128::std_dev_exact(&wide, Entire)?, Bid128::MAX);
    let tiny = Bid64::MIN_POSITIVE_SUBNORMAL;
    assert_eq!(
        Bid64::std_dev_exact(&[tiny, tiny.with_sign(true)], Entire)?,
        tiny
    );
    Ok(())
}

#[test]
fn compare_with_integer_square_boundaries() -> Test {
    type F = Fixed32<0>;
    for n in 2..=23i32 {
        let xs: Vec<_> = (0..n).map(|i| F::from_raw(i * i % 27 - 13)).collect();
        let mut sum = 0u64;
        for (i, a) in xs.iter().enumerate() {
            for b in &xs[..i] {
                sum += u64::from(a.raw().abs_diff(b.raw())).pow(2);
            }
        }
        for (p, d) in [(Entire, n * n), (Sample, n * (n - 1))] {
            let d = d as u64;
            let floor = (sum / d).isqrt();
            let mid = d * (2 * floor + 1).pow(2);
            let near =
                floor + u64::from(4 * sum > mid || (4 * sum == mid && !floor.is_multiple_of(2)));
            assert_eq!(F::std_dev(&xs, p)?.raw(), near as i32);
            let (down, flags) = F::std_dev_round(&xs, p, Rounding::Floor)?;
            assert_eq!(down.raw(), floor as i32);
            assert_eq!(flags.contains(Status::INEXACT), floor * floor * d != sum);
        }
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn context_root_avoids_double_rounding() -> Test {
    use numkit::{Context, Decimal};
    let xs = [Decimal::from(0), Decimal::from(2)];
    let mut cx = Context::new(8)?.with_rounding(Rounding::Ceiling);
    assert_eq!(cx.std_dev(&xs, Sample)?, "1.4142136".parse()?);
    assert!(cx.status().contains(Status::INEXACT));
    let mut cx = Context::new(8)?.with_rounding(Rounding::Floor);
    assert_eq!(cx.std_dev(&xs, Sample)?, "1.4142135".parse()?);
    assert_eq!(Decimal::std_dev_exact(&xs, Entire)?, Decimal::from(1));
    Ok(())
}
