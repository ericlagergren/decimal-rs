//! Subdivision must make strict progress and keep closed coverage.
#![cfg(test)]

use numkit::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalMean, DotNetDecimal,
    Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Interval,
    IntervalEndpoint, Numeric, Scaled96, Scaled128, Scaled256,
};

type I = Fixed32<0>;

fn ints(a: i32, b: i32) -> Interval<I> {
    Interval::new(I::from_raw(a), I::from_raw(b)).unwrap()
}

#[test]
fn integer_grid() {
    for a in -18..=18 {
        for b in a..=18 {
            let x = ints(a, b);
            let sum = a + b;
            let floor = sum.div_euclid(2);
            let mid = if sum % 2 != 0 && floor % 2 != 0 {
                floor + 1
            } else {
                floor
            };
            assert_eq!(x.try_midpoint().unwrap().raw(), mid);
            assert_eq!(x.try_radius().unwrap().raw(), (mid - a).max(b - mid));
            if b - a <= 1 {
                assert_eq!(x.try_bisect().unwrap(), None);
            } else {
                let (left, right) = x.try_bisect().unwrap().unwrap();
                assert_eq!((left, right), (ints(a, mid), ints(mid, b)));
                assert!(a < mid && mid < b);
                assert_eq!(left.hull(right), x);
            }
        }
    }
}

#[test]
fn signed_extrema_and_radius_overflow() {
    let x = ints(i32::MIN, i32::MAX);
    assert_eq!(x.try_midpoint(), Ok(I::ZERO));
    assert_eq!(x.try_radius(), Err(ConversionError::Range));
    assert!(x.try_bisect().unwrap().is_some());
    for a in [i32::MIN, i32::MAX - 2] {
        let x = ints(a, a + 2);
        assert_eq!(x.try_midpoint().unwrap().raw(), a + 1);
        assert_eq!(x.try_radius().unwrap().raw(), 1);
    }
    let x = Interval::new(Bid256::MIN, Bid256::MAX).unwrap();
    assert_eq!(x.try_midpoint(), Ok(Bid256::ZERO));
    assert_eq!(x.try_radius(), Ok(Bid256::MAX));
    let hi = Dpd32::MAX;
    let mid = hi.next_down();
    let x = Interval::new(mid.next_down(), hi).unwrap();
    assert_eq!(x.try_midpoint(), Ok(mid));
    assert_eq!(x.try_radius(), Ok(hi - mid));
    assert_eq!(Interval::new(mid, hi).unwrap().try_bisect(), Ok(None));
}

#[test]
fn tiny_intervals_and_zero_signs() {
    let tiny = Bid32::MIN_POSITIVE_SUBNORMAL;
    let z = Bid32::ZERO;
    let x = Interval::new(-tiny, z).unwrap();
    let m = x.try_midpoint().unwrap();
    assert!(m.is_zero() && m.is_sign_negative());
    assert_eq!(x.try_radius(), Ok(tiny));
    assert_eq!(x.try_bisect(), Ok(None));
    let x = Interval::new(-tiny, tiny).unwrap();
    let (a, b) = x.try_bisect().unwrap().unwrap();
    assert_eq!(a.upper(), z);
    assert_eq!(b.lower(), z);
    assert_eq!(x.try_radius(), Ok(tiny));
    for (lo, hi) in [(-z, -z), (-z, z), (z, z)] {
        let x = Interval::new(lo, hi).unwrap();
        let radius = x.try_radius().unwrap();
        assert!(radius.is_zero() && !radius.is_sign_negative());
        assert_eq!(x.try_bisect(), Ok(None));
    }
}

#[test]
fn radius_accounts_for_midpoint_rounding_and_sticky_digits() {
    let ten = Bid32::parse_exact("10").unwrap();
    let x = Interval::new(ten.next_down(), ten.next_up()).unwrap();
    assert_eq!(x.try_midpoint(), Ok(ten));
    assert_eq!(x.try_radius(), Ok(ten.next_up() - ten));
    let x = Interval::new(-Bid32::MIN_POSITIVE_SUBNORMAL, Bid32::ONE + Bid32::ONE).unwrap();
    assert_eq!(x.try_midpoint(), Ok(Bid32::ONE));
    assert_eq!(x.try_radius(), Ok(Bid32::ONE.next_up()));
    let tiny = Scaled128::new(-1, i32::MAX);
    let huge = Scaled128::new(2, i32::MIN);
    let x = Interval::new(tiny, huge).unwrap();
    assert_eq!(x.try_midpoint(), Ok(Scaled128::new(1, i32::MIN)));
    assert!(x.try_radius().unwrap() > x.try_midpoint().unwrap());
}

#[test]
fn every_endpoint_format() {
    fn check<T: IntervalEndpoint + DecimalMean + core::fmt::Debug>() {
        let one = T::try_from_exact(&Bid32::ONE).unwrap();
        let two = T::try_from_exact(&(Bid32::ONE + Bid32::ONE)).unwrap();
        let zero = T::try_from_exact(&Bid32::ZERO).unwrap();
        let x = Interval::new(zero, two).unwrap();
        let (a, b) = x.try_bisect().unwrap().unwrap();
        assert_eq!(a.bounds(), (zero, one));
        assert_eq!(b.bounds(), (one, two));
        assert_eq!(x.try_radius(), Ok(one));
    }
    check::<Fixed32<0>>();
    check::<Fixed64<2>>();
    check::<Fixed96<3>>();
    check::<Fixed128<4>>();
    check::<Fixed256<5>>();
    check::<Numeric<7, 2>>();
    check::<Compact64>();
    check::<DotNetDecimal>();
    check::<Scaled96>();
    check::<Scaled128>();
    check::<Scaled256>();
    check::<Bid32>();
    check::<Bid64>();
    check::<Bid96>();
    check::<Bid128>();
    check::<Bid256>();
    check::<Dpd32>();
    check::<Dpd64>();
    check::<Dpd96>();
    check::<Dpd128>();
    check::<Dpd256>();
}
