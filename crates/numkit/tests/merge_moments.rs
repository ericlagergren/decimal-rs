//! The partition order and the choice of a streaming or slice API must
//! not affect the coefficient, quantum or final conditions.
use numkit::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, ExactCovariance, ExactVariance, Fixed32, Fixed64, Fixed96, Fixed128,
    Fixed256, Numeric,
    Population::{Entire, Sample},
    Rounding, Scaled96, Scaled128, Scaled256,
};

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::HalfUp,
    Rounding::Floor,
    Rounding::Ceiling,
    Rounding::Up,
    Rounding::Down,
    Rounding::ZeroFiveUp,
];

#[test]
fn partitioned() {
    macro_rules! check {
        ($t:ty) => {{
            type T = $t;
            let xs = ["-1.25", "0.50", "2.00", "1.25", "-1.50"].map(|s| T::parse_exact(s).unwrap());
            let ys = ["-1.50", "4.00", "0.00", "-2.00", "1.25"].map(|s| T::parse_exact(s).unwrap());
            let mut v = ExactVariance::<T>::default();
            let mut c = ExactCovariance::<T>::new();
            for (x, y) in xs.into_iter().zip(ys).rev() {
                let mut a = ExactVariance::<T, 10>::new();
                let mut b = ExactCovariance::<T, 10>::new();
                a.push(x).unwrap();
                b.push(x, y).unwrap();
                v.merge(&a).unwrap();
                c.merge(&b).unwrap();
            }
            assert_eq!(v.len(), xs.len() as u64);
            assert_eq!(v.len(), c.len());
            for p in [Entire, Sample] {
                for mode in MODES {
                    assert_eq!(v.variance_round(p, mode), T::variance_round(&xs, p, mode));
                    assert_eq!(v.std_dev_round(p, mode), T::std_dev_round(&xs, p, mode));
                    assert_eq!(
                        c.covariance_round(p, mode),
                        T::covariance_round(&xs, &ys, p, mode)
                    );
                }
            }
        }};
    }
    check!(Fixed32<2>);
    check!(Fixed64<2>);
    check!(Fixed96<2>);
    check!(Fixed128<2>);
    check!(Fixed256<2>);
    check!(Numeric<9,2>);
    check!(Scaled96);
    check!(Scaled128);
    check!(Scaled256);
    check!(Compact64);
    check!(DotNetDecimal);
    check!(Bid32);
    check!(Bid64);
    check!(Bid96);
    check!(Bid128);
    check!(Bid256);
    check!(Dpd32);
    check!(Dpd64);
    check!(Dpd96);
    check!(Dpd128);
    check!(Dpd256);
}

#[test]
fn const_merge_and_repeated_finish() {
    type T = Fixed64<0>;
    const V: ExactVariance<T> = {
        let mut left = ExactVariance::<T>::new();
        let mut right = ExactVariance::<T>::new();
        assert!(left.push(T::from_raw(2)).is_ok());
        assert!(right.push(T::from_raw(6)).is_ok());
        assert!(left.merge(&right).is_ok());
        left
    };
    const STD: Result<T, ConversionError> = V.std_dev_exact(Entire);
    assert_eq!(STD, Ok(T::from_raw(2)));
    assert_eq!(V.variance_exact(Sample), Ok(T::from_raw(8)));
    let mut z = V.clone();
    z.push(T::from_raw(4)).unwrap();
    assert_eq!(z.variance_exact(Sample), Ok(T::from_raw(4)));
    assert_eq!(z.variance_exact(Entire), Err(ConversionError::Inexact));
    assert_eq!(z.std_dev_exact(Sample), Ok(T::from_raw(2)));
}

#[test]
fn capacity_count_and_nonfinite_fail_before_commit() {
    let mut z = ExactCovariance::<Bid64, 1>::new();
    assert!(z.is_empty());
    assert_eq!(z.covariance(Entire), Err(ConversionError::Invalid));
    z.push(Bid64::ONE, Bid64::ONE).unwrap();
    let (a, b) = (
        "1e36".parse::<Bid64>().unwrap(),
        "1e-36".parse::<Bid64>().unwrap(),
    );
    // The dot still fits. A later column fails.
    assert_eq!(z.push(a, b), Err(ConversionError::Range));
    assert_eq!(
        z.push(Bid64::ONE, Bid64::NAN),
        Err(ConversionError::NonFinite)
    );
    let mut rhs = ExactCovariance::<Bid64>::new();
    rhs.push(a, b).unwrap();
    assert_eq!(z.merge(&rhs), Err(ConversionError::Range));
    assert_eq!(z.len(), 1);
    assert!(z.covariance_exact(Entire).unwrap().is_zero());
    z.push(Bid64::ZERO, Bid64::ZERO).unwrap();
    assert_eq!(z.covariance_exact(Entire), Ok("0.25".parse().unwrap()));

    let mut zero = ExactVariance::<Bid32, 0>::new();
    zero.push(Bid32::ZERO).unwrap();
    assert_eq!(zero.push(Bid32::ONE), Err(ConversionError::Range));
    assert_eq!(zero.len(), 1);

    type T = Fixed32<0>;
    let mut v = ExactVariance::<T>::new();
    v.push(T::MAX).unwrap();
    for _ in 0..63 {
        v.merge(&v.clone()).unwrap();
    }
    assert_eq!(v.merge(&v.clone()), Err(ConversionError::Range));
    assert_eq!(v.len(), 1 << 63);
    assert_eq!(v.variance_exact(Entire), Ok(T::ZERO));
}

#[test]
fn widely_separated_exponents_and_signed_minima() {
    let mut z = ExactVariance::<Bid256>::new();
    let xs = [Bid256::MIN_POSITIVE_SUBNORMAL, Bid256::ONE, Bid256::MAX];
    for x in xs {
        z.push(x).unwrap();
    }
    for mode in MODES {
        let (a, sa) = z.std_dev_round(Entire, mode).unwrap();
        let (b, sb) = Bid256::std_dev_round(&xs, Entire, mode).unwrap();
        assert_eq!((a.to_bits(), sa), (b.to_bits(), sb));
    }
    type W = Fixed256<17>;
    let mut z = ExactVariance::<W>::new();
    z.push(W::MIN).unwrap();
    z.push(W::MIN.checked_add(W::from_i128(2)).unwrap())
        .unwrap();
    assert_eq!(z.std_dev_exact(Entire), Ok(W::from_i128(1)));
}

#[test]
fn two_count_divisions_keep_a_nonzero_remainder() {
    type T = Fixed64<0>;
    let mut z = ExactVariance::<T>::new();
    z.push(T::from_raw(1)).unwrap();
    z.push(T::from_raw(3)).unwrap();
    for _ in 0..62 {
        z.merge(&z.clone()).unwrap();
    }
    assert_eq!(z.std_dev_exact(Entire), Ok(T::from_raw(1)));
    assert_eq!(z.std_dev_exact(Sample), Err(ConversionError::Inexact));
    assert_eq!(
        z.std_dev_round(Sample, Rounding::Ceiling).unwrap().0.raw(),
        2
    );
    assert_eq!(z.std_dev_round(Sample, Rounding::Down).unwrap().0.raw(), 1);
}

#[test]
fn sparse_square_matches_the_full_covariance() -> Result<(), ConversionError> {
    let mut variance = ExactVariance::<Bid256, 64>::new();
    let mut covariance = ExactCovariance::<Bid256, 64>::new();
    for i in [-2, 1, 2, -1, 0] {
        let sign = if i < 0 { "-" } else { "" };
        let text = format!("{sign}{}e{}", "9876543211".repeat(7), i * 300);
        let x = Bid256::parse_exact(&text)?;
        variance.push(x)?;
        covariance.push(x, x)?;
    }
    // Repeated merges exercise the high bits of signed aggregate digits.
    for _ in 0..61 {
        variance.merge(&variance.clone())?;
        covariance.merge(&covariance.clone())?;
    }
    for mode in MODES {
        for p in [Entire, Sample] {
            let (v, vs) = variance.variance_round(p, mode)?;
            let (c, cs) = covariance.covariance_round(p, mode)?;
            assert_eq!((v.to_bits(), vs), (c.to_bits(), cs));
        }
    }
    Ok(())
}
