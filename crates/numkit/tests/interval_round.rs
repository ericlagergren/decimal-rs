//! Unique rounding from finite closed intervals.
#![cfg(test)]
use numkit::{Bid32, Bid64, ConversionError, Dpd32, Fixed32, Interval, Numeric, Rounding};

type Tenths = Fixed32<1>;
type Integer = Fixed32<0>;

fn range(lo: i32, hi: i32) -> Interval<Tenths> {
    Interval::new(Tenths::from_raw(lo), Tenths::from_raw(hi)).unwrap()
}

// Round signed tenths to integers without using the decimal kernels.
fn rounded(x: i32, mode: Rounding) -> i32 {
    let q = x.abs() / 10;
    let r = x.abs() % 10;
    let away = r != 0
        && match mode {
            Rounding::HalfEven => r > 5 || (r == 5 && q % 2 != 0),
            Rounding::HalfUp => r >= 5,
            Rounding::HalfDown => r > 5,
            Rounding::HalfCeiling => r > 5 || (r == 5 && x > 0),
            Rounding::HalfFloor => r > 5 || (r == 5 && x < 0),
            Rounding::Down => false,
            Rounding::Up => true,
            Rounding::Floor => x < 0,
            Rounding::Ceiling => x > 0,
            Rounding::ZeroFiveUp => q % 5 == 0,
        };
    x.signum() * (q + i32::from(away))
}

#[test]
fn grid_including_jumps_and_ties() {
    for mode in [
        Rounding::HalfEven,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
        Rounding::Down,
        Rounding::Up,
        Rounding::Floor,
        Rounding::Ceiling,
        Rounding::ZeroFiveUp,
    ] {
        for lo in -115..=115 {
            for hi in lo..=lo + 20 {
                let n = rounded(lo, mode);
                let same = (lo..=hi).all(|x| rounded(x, mode) == n);
                assert_eq!(
                    range(lo, hi).try_round_to::<Integer>(mode),
                    Ok(same.then_some(Integer::from_raw(n))),
                    "[{lo}, {hi}] {mode:?}"
                );
            }
        }
    }
}

#[test]
fn zero_sign_and_underflow() {
    let x = Interval::new(-Bid64::ZERO, Bid64::ZERO).unwrap();
    assert_eq!(x.try_round_to::<Bid32>(Rounding::Down), Ok(None));
    assert_eq!(
        x.try_round_to::<Integer>(Rounding::Down),
        Ok(Some(Integer::ZERO))
    );
    let tiny = Bid64::MIN_POSITIVE_SUBNORMAL;
    let x = Interval::new(-tiny, tiny).unwrap();
    assert_eq!(x.try_round_to::<Dpd32>(Rounding::HalfEven), Ok(None));
    let x = Interval::new(-tiny, -Bid64::ZERO).unwrap();
    let y = x
        .try_round_to::<Dpd32>(Rounding::HalfEven)
        .unwrap()
        .unwrap();
    assert!(y.is_zero() && y.is_sign_negative());
}

#[test]
fn rounding_crosses_a_decade_and_preserves_lower_quantum() {
    let a = Bid64::parse_exact("9.9999995").unwrap();
    let b = Bid64::parse_exact("10.000004").unwrap();
    let x = Interval::new(a, b).unwrap();
    assert_eq!(
        x.try_round_to::<Dpd32>(Rounding::HalfEven),
        Ok(Some(Dpd32::parse_exact("10").unwrap()))
    );
    assert_eq!(x.try_round_to::<Dpd32>(Rounding::HalfDown), Ok(None));
    let x = Interval::new(Bid64::parse_exact("1.00").unwrap(), Bid64::ONE).unwrap();
    let y = x.try_round_to::<Bid32>(Rounding::Up).unwrap().unwrap();
    assert_eq!(y.exponent(), -2);
}

#[test]
fn overflow_including_finite_saturation() {
    let x = Interval::new(Bid64::ONE, Bid64::MAX).unwrap();
    for mode in [Rounding::Down, Rounding::Up] {
        assert_eq!(x.try_round_to::<Bid32>(mode), Err(ConversionError::Range));
    }
    assert_eq!(
        range(99, 100).try_round_to::<Numeric<1, 0>>(Rounding::Down),
        Err(ConversionError::Range)
    );
}

#[test]
fn magnitude_and_mignitude_are_independent() {
    for lo in -4..=4 {
        for hi in lo..=4 {
            let x = range(lo, hi);
            assert_eq!(x.try_magnitude().unwrap().raw(), lo.abs().max(hi.abs()));
            assert_eq!(
                x.try_mignitude().unwrap().raw(),
                (lo..=hi).map(i32::abs).min().unwrap()
            );
        }
    }
    let x = range(i32::MIN, -3);
    assert_eq!(x.try_magnitude(), Err(ConversionError::Range));
    assert_eq!(x.try_mignitude().unwrap().raw(), 3);
    assert_eq!(range(i32::MIN, 1).try_mignitude(), Ok(Tenths::ZERO));
    assert_eq!(
        range(i32::MIN, i32::MIN).try_mignitude(),
        Err(ConversionError::Range)
    );
}

#[test]
fn minimum_coefficient_at_a_finer_scale() {
    use numkit::Scaled128;

    let small = Scaled128::new(i128::MIN, 1);
    let large = Scaled128::new(i128::MAX, 0);
    let crossing = Interval::new(small, large).unwrap();
    assert_eq!(crossing.try_magnitude(), Ok(large));
    assert_eq!(crossing.try_abs(), Interval::new(Scaled128::ZERO, large));

    let negative = Interval::new(Scaled128::new(-i128::MAX, 0), small).unwrap();
    assert_eq!(negative.try_magnitude(), Ok(large));
    assert_eq!(negative.try_mignitude(), Err(ConversionError::Range));
    assert_eq!(negative.try_abs(), Err(ConversionError::Range));

    let beyond = Interval::new(Scaled128::new(i128::MIN, 0), large).unwrap();
    assert_eq!(beyond.try_magnitude(), Err(ConversionError::Range));
    assert_eq!(beyond.try_abs(), Err(ConversionError::Range));
}

#[test]
fn tied_magnitudes_keep_the_lower_endpoints_scale() {
    use numkit::Scaled128;

    let x = Interval::new(Scaled128::new(-100, 2), Scaled128::new(1, 0)).unwrap();
    assert_eq!(x.try_magnitude().unwrap().scale(), 2);
    assert_eq!(x.try_abs().unwrap().bounds().1.scale(), 2);
}
