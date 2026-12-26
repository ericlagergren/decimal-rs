//! Independent scaled-integer checks for outward bounds.
#![cfg(test)]
use numkit::{
    Bid32 as B, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd128, Fixed32, Fixed64,
    Fixed96, Fixed128, Fixed256, Interval, IntervalEndpoint, Scaled96, Scaled128, Scaled256,
};

type F = Fixed32<1>;
fn range(a: i32, b: i32) -> Interval<F> {
    Interval::new(F::from_raw(a), F::from_raw(b)).unwrap()
}

#[test]
fn sets_and_domain() {
    let a = range(-4, 7);
    let b = range(7, 14);
    assert_eq!(a.intersection(b), Some(range(7, 7)));
    assert_eq!(a.intersection(range(8, 9)), None);
    assert!(a.hull(b).encloses(b));
    assert_eq!(a.try_neg().unwrap(), range(-7, 4));
    assert_eq!(a.try_abs().unwrap(), range(0, 7));
    assert_eq!(a.try_width().unwrap().raw(), 11);
    assert_eq!(a.try_square().unwrap(), range(0, 5));
    assert_eq!(a.try_mul(a).unwrap(), range(-3, 5));
    assert_eq!(a.try_sqrt(), Err(ConversionError::Invalid));
    assert_eq!(range(0, 20).try_sqrt().unwrap(), range(0, 15));
    assert_eq!(a.try_div(a), Err(ConversionError::DivisionByZero));
    assert_eq!(
        a.try_div(range(-1, 0)),
        Err(ConversionError::DivisionByZero)
    );
    assert_eq!(
        Interval::new(B::ONE, B::ZERO),
        Err(ConversionError::Invalid)
    );
    assert_eq!(Interval::singleton(B::NAN), Err(ConversionError::NonFinite));
    assert_eq!(
        Interval::new(B::ZERO, B::INFINITY),
        Err(ConversionError::NonFinite)
    );
    let z = Interval::new(-B::ZERO, B::ZERO).unwrap();
    assert!(z.is_singleton() && z.contains_zero());
    assert_eq!(z.try_div(z), Err(ConversionError::DivisionByZero));
    assert_eq!(z.try_ln(), Err(ConversionError::Invalid));
    let max = Interval::singleton(B::MAX).unwrap();
    assert_eq!(max.try_add(max), Err(ConversionError::Range));
    let min = range(i32::MIN, i32::MIN);
    assert_eq!(min.try_neg(), Err(ConversionError::Range));
    assert_eq!(min.try_sub(min).unwrap(), range(0, 0));
}

#[test]
fn directed_and_fused() {
    let a = Interval::<F>::enclose(&B::parse_exact("-1.23").unwrap()).unwrap();
    assert_eq!(a, range(-13, -12));
    let tiny = Interval::singleton(B::MIN_POSITIVE_SUBNORMAL).unwrap();
    let two = Interval::singleton(B::try_from(2).unwrap()).unwrap();
    assert_eq!(
        tiny.try_div(two).unwrap().bounds(),
        (B::ZERO, B::MIN_POSITIVE_SUBNORMAL)
    );
    let a = Interval::singleton(B::MAX).unwrap();
    assert_eq!(a.try_mul_add(two, a.try_neg().unwrap()).unwrap(), a);
    let a = Interval::singleton(B::ONE).unwrap();
    assert_eq!(a.try_ln().unwrap().bounds(), (B::ZERO, B::ZERO));
    let (lo, hi) = a.try_exp().unwrap().bounds();
    assert_eq!(lo.to_string(), "2.718281");
    assert_eq!(lo.next_up(), hi);
    let a = Interval::singleton(DotNetDecimal::new(false, 1, 0).unwrap()).unwrap();
    let b = Interval::singleton(DotNetDecimal::new(false, 1, 28).unwrap()).unwrap();
    assert_eq!(
        a.try_add(b).unwrap().lower(),
        DotNetDecimal::new(false, 10u128.pow(28) + 1, 28).unwrap()
    );
    let ten = Interval::singleton(DotNetDecimal::new(false, 10, 0).unwrap()).unwrap();
    let sum = ten.try_add(b).unwrap();
    assert_eq!(sum.lower(), ten.lower());
    assert!(sum.upper() > ten.upper());
}

#[test]
fn exact_rational_grid() {
    for a in -4..=4 {
        for b in a..=4 {
            for c in -4..=4 {
                for d in c..=4 {
                    let (x, y) = (range(a, b), range(c, d));
                    assert_eq!(x.try_add(y).unwrap(), range(a + c, b + d));
                    assert_eq!(x.try_sub(y).unwrap(), range(a - d, b - c));
                    let p = x.try_mul(y).unwrap();
                    let f = x.try_mul_add(y, range(-1, 2)).unwrap();
                    let q = (!y.contains_zero()).then(|| x.try_div(y).unwrap());
                    for i in a..=b {
                        for j in c..=d {
                            assert!(10 * p.lower().raw() <= i * j && i * j <= 10 * p.upper().raw());
                            assert!(
                                10 * f.lower().raw() <= i * j - 10
                                    && i * j + 20 <= 10 * f.upper().raw()
                            );
                            if let Some(q) = q {
                                let n = 10 * i * j.signum();
                                assert!(
                                    q.lower().raw() * j.abs() <= n
                                        && n <= q.upper().raw() * j.abs()
                                );
                            }
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn endpoints() {
    fn check<T: IntervalEndpoint + core::fmt::Debug>() {
        let one = T::try_from_exact(&B::ONE).unwrap();
        let three = T::try_from_exact(&B::try_from(3).unwrap()).unwrap();
        let x = Interval::singleton(one).unwrap();
        let y = Interval::singleton(three).unwrap();
        let third = x.try_div(y).unwrap();
        assert!(!third.is_singleton());
        assert!(third.try_mul(y).unwrap().contains(one));
        assert!(
            x.try_mul_add(y, x)
                .unwrap()
                .try_sqrt()
                .unwrap()
                .contains(x.try_add(x).unwrap().lower())
        );
    }
    check::<B>();
    check::<numkit::Bid64>();
    check::<numkit::Bid96>();
    check::<numkit::Bid128>();
    check::<Bid256>();
    check::<numkit::Dpd32>();
    check::<numkit::Dpd64>();
    check::<numkit::Dpd96>();
    check::<Dpd128>();
    check::<numkit::Dpd256>();
    check::<Fixed32<2>>();
    check::<Fixed64<2>>();
    check::<Fixed96<2>>();
    check::<Fixed128<2>>();
    check::<Fixed256<2>>();
    check::<numkit::Numeric<5, 2>>();
    check::<Compact64>();
    check::<Scaled96>();
    check::<Scaled128>();
    check::<Scaled256>();
    check::<DotNetDecimal>();
    let a = Interval::singleton(Fixed64::<-1>::from_raw(1)).unwrap();
    assert_eq!(
        a.try_sqrt().unwrap().bounds(),
        (Fixed64::from_raw(0), Fixed64::from_raw(1))
    );
}
