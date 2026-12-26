//! Permutations, partial reductions, capacity boundaries and final rounding.

use numkit::{
    Bid32, Bid64, Bid128, ConversionError, Dpd32, Dpd64, Dpd128, ExactDot, ExactSum, Fixed32,
    Fixed64, Fixed96, Fixed128, Fixed256, Rounding, Status,
};

#[test]
fn fixed_reductions() {
    macro_rules! check {
        ($t:ident) => {{
            let mut sum = ExactSum::<$t<2>>::new();
            let a = $t::<2>::MAX;
            sum.push(a).unwrap();
            sum.push(a).unwrap();
            assert_eq!(sum.clone().finish(), Err(ConversionError::Range));
            let mut other = ExactSum::<$t<2>>::new();
            other.push(a.checked_neg().unwrap()).unwrap();
            sum.merge(&other).unwrap();
            assert_eq!(sum.finish(), Ok(a));
            let mut dot = ExactDot::<$t<2>>::new();
            dot.add_product("0.05".parse().unwrap(), "0.10".parse().unwrap())
                .unwrap();
            assert_eq!(
                dot.clone()
                    .finish_round::<2>(Rounding::HalfEven)
                    .unwrap()
                    .to_string(),
                "0.00"
            );
            dot.merge(&dot.clone()).unwrap();
            assert_eq!(
                dot.finish_round::<2>(Rounding::HalfEven)
                    .unwrap()
                    .to_string(),
                "0.01"
            );
            let mut large = ExactDot::<$t<0>>::new();
            let max = $t::<0>::MAX;
            let min = $t::<0>::MIN;
            large.add_product(min, min).unwrap();
            large.add_product(min, max).unwrap();
            assert_eq!(
                large.clone().finish_round::<0>(Rounding::Down),
                Err(ConversionError::Range)
            );
            large.add_product(min, "1".parse().unwrap()).unwrap();
            assert_eq!(large.finish_round::<0>(Rounding::HalfEven), Ok($t::ZERO));
        }};
    }
    check!(Fixed32);
    check!(Fixed64);
    check!(Fixed96);
    check!(Fixed128);
    check!(Fixed256);
}

#[test]
fn cancellation_across_the_entire_exponent_range() {
    macro_rules! check {
        ($t:ty) => {{
            let max = <$t>::MAX;
            let min = <$t>::MIN_POSITIVE_SUBNORMAL;
            let even = Rounding::HalfEven;
            for xs in [
                [max, min, -max],
                [min, -max, max],
                [max, -max, min],
                [-max, min, max],
            ] {
                let mut s = ExactSum::<$t>::new();
                for v in xs {
                    s.push(v).unwrap();
                }
                let (x, f) = s.finish_round(even);
                assert_eq!(x.to_bits(), min.to_bits());
                assert_eq!(f, Status::SUBNORMAL);
            }
            let mut d = ExactDot::<$t>::new();
            d.add_product(max, max).unwrap();
            assert!(d.clone().finish_round(even).0.is_infinite());
            d.add_product(min, min).unwrap();
            let mut rhs = ExactDot::<$t>::new();
            rhs.add_product(-max, max).unwrap();
            d.merge(&rhs).unwrap();
            assert_eq!(d.len(), 3);
            assert_eq!(d.clone().finish_round(Rounding::Ceiling).0, min);
            let (x, f) = d.finish_round(even);
            assert!(x.is_zero());
            assert_eq!(
                f,
                Status::UNDERFLOW
                    | Status::SUBNORMAL
                    | Status::ROUNDED
                    | Status::INEXACT
                    | Status::CLAMPED
            );
            let mut a = ExactSum::<$t>::new();
            a.push(max).unwrap();
            a.push(-min).unwrap();
            assert_eq!(a.clone().finish_round(even).0, max);
            assert_eq!(a.finish_round(Rounding::Floor).0, max.next_down());
        }};
    }
    check!(Bid32);
    check!(Dpd32);
    check!(Bid64);
    check!(Dpd64);
    check!(Bid128);
    check!(Dpd128);
}

#[test]
fn rejected_inputs_and_zero_policy() {
    let mut s = ExactSum::<Bid64>::new();
    assert_eq!(s.push(Bid64::NAN), Err(ConversionError::NonFinite));
    assert!(s.is_empty());
    assert_eq!(
        s.clone().finish_round(Rounding::Floor).0.to_bits(),
        Bid64::ZERO.to_bits()
    );
    s.push("-0.00".parse().unwrap()).unwrap();
    assert_eq!(
        s.clone().finish_round(Rounding::Ceiling).0.to_string(),
        "-0.00"
    );
    s.push("0.000".parse().unwrap()).unwrap();
    assert_eq!(
        s.clone().finish_round(Rounding::Floor).0.to_string(),
        "-0.000"
    );
    assert_eq!(s.finish_round(Rounding::HalfEven).0.to_string(), "0.000");
    let mut d = ExactDot::<Dpd128>::new();
    assert_eq!(
        d.add_product(Dpd128::ZERO, Dpd128::INFINITY),
        Err(ConversionError::NonFinite)
    );
    assert!(d.is_empty());
}

#[test]
fn merge_up_to_term_limit() {
    let mut half = ExactSum::<Bid64>::new();
    half.push(Bid64::MAX).unwrap();
    let mut all = half.clone();
    for _ in 0..63 {
        half.merge(&half.clone()).unwrap();
        all.merge(&half).unwrap();
    }
    assert_eq!(all.len(), u64::MAX);
    assert_eq!(all.merge(&half), Err(ConversionError::Range));
    assert_eq!(all.push(Bid64::ONE), Err(ConversionError::Range));
    assert_eq!(all.len(), u64::MAX);
    assert!(
        all.finish_round(Rounding::HalfEven)
            .1
            .contains(Status::OVERFLOW)
    );
}

#[cfg(feature = "alloc")]
#[test]
fn arbitrary_precision_oracle() {
    use numkit::{Context, Decimal};
    macro_rules! compare {
        ($t:ty,$ctx:ident) => {{
            let mut seed = 0x582d9ab248137c1d_u128;
            let mut sample = || loop {
                seed ^= seed << 23;
                seed ^= seed >> 17;
                seed ^= seed << 26;
                let x = <$t>::from_bits(seed as _);
                if x.is_finite() {
                    break x;
                }
            };
            for _ in 0..16 {
                let mut s = ExactSum::<$t>::new();
                let mut d = ExactDot::<$t>::new();
                let mut a = None;
                let mut b = None;
                for _ in 0..9 {
                    let (x, y) = (sample(), sample());
                    s.push(x).unwrap();
                    d.add_product(x, y).unwrap();
                    let t = Decimal::from(x);
                    let p = &t * &Decimal::from(y);
                    a = Some(match a {
                        None => t,
                        Some(v) => v + t,
                    });
                    b = Some(match b {
                        None => p,
                        Some(v) => v + p,
                    });
                }
                let (a, b) = (a.unwrap(), b.unwrap());
                for mode in [
                    Rounding::HalfEven,
                    Rounding::HalfUp,
                    Rounding::HalfDown,
                    Rounding::HalfCeiling,
                    Rounding::HalfFloor,
                    Rounding::Ceiling,
                    Rounding::Floor,
                    Rounding::Up,
                    Rounding::Down,
                    Rounding::ZeroFiveUp,
                ] {
                    for ((x, f), expected) in [
                        (s.clone().finish_round(mode), &a),
                        (d.clone().finish_round(mode), &b),
                    ] {
                        let mut ctx = Context::$ctx.with_rounding(mode);
                        let rounded = ctx.round(expected);
                        let bits = <$t>::round_from(&rounded, mode).0.to_bits();
                        assert_eq!((x.to_bits(), f), (bits, ctx.status()));
                    }
                }
            }
        }};
    }
    compare!(Bid32, DECIMAL32);
    compare!(Dpd32, DECIMAL32);
    compare!(Bid64, DECIMAL64);
    compare!(Dpd64, DECIMAL64);
    compare!(Bid128, DECIMAL128);
    compare!(Dpd128, DECIMAL128);
}

#[test]
fn exact_window_edges() -> Result<(), ConversionError> {
    macro_rules! check {
        ($t:ty) => {{
            type T = $t;
            #[cfg(feature = "alloc")]
            {
                assert!(size_of::<ExactSum<T>>() <= 264);
                assert!(size_of::<ExactDot<T>>() <= 264);
            }
            let tiny = T::MIN_POSITIVE_SUBNORMAL;
            let mut lo = ExactSum::<T>::new();
            lo.push(tiny)?;
            let mut hi = ExactSum::<T>::new();
            hi.push(T::MAX)?;
            hi.push(T::MIN)?;
            for (mut lhs, rhs) in [(lo.clone(), &hi), (hi.clone(), &lo)] {
                lhs.merge(rhs)?;
                assert_eq!(
                    lhs.mean_round(Rounding::HalfEven)?,
                    T::mean_round(&[T::MAX, tiny, T::MIN], Rounding::HalfEven)?
                );
                assert_eq!(lhs.finish_round(Rounding::HalfEven).0, tiny);
            }
            let mut products = ExactDot::<T>::new();
            products.add_product(T::MAX, T::MAX)?;
            products.add_product(tiny, tiny)?;
            products.add_product(T::MIN, T::MAX)?;
            let (rounded, flags) = products.finish_round(Rounding::Ceiling);
            assert_eq!(rounded, tiny);
            assert!(flags.contains(Status::UNDERFLOW | Status::INEXACT));
        }};
    }
    check!(numkit::Bid96);
    check!(numkit::Dpd96);
    check!(Bid128);
    check!(Dpd128);
    Ok(())
}
