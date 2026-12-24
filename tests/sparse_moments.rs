//! Thresholds, independent axes, capacity fallback and late failures.
use decimal::{Bid128 as D, ConversionError, ExactCovariance, ExactVariance, Population, Rounding};

#[test]
fn across_windows() {
    // The first 16 distinct exponents can fit the internal state.
    // More than 16 require replay. Independent columns have spare room.
    for (groups, gap) in [
        (2, 287),
        (2, 288),
        (2, 289),
        (4, 600),
        (16, 300),
        (17, 300),
        (20, 300),
    ] {
        let xs: Vec<D> = (0..groups * 2)
            .map(|i| {
                format!("{}e{}", i % 9 - 4, (i % groups - groups / 2) * gap)
                    .parse()
                    .unwrap()
            })
            .collect();
        let ys: Vec<_> = xs.iter().rev().map(|x| -*x).collect();
        let mut variance = ExactVariance::<D, 64>::new();
        let mut cov = ExactCovariance::<D, 64>::new();
        for (&x, &y) in xs.iter().zip(&ys) {
            variance.push(x).unwrap();
            cov.push(x, y).unwrap();
        }
        let bits = |(v, f): (D, decimal::Status)| (v.to_bits(), f);
        for population in [Population::Entire, Population::Sample] {
            for mode in [
                Rounding::HalfEven,
                Rounding::HalfDown,
                Rounding::HalfUp,
                Rounding::Up,
                Rounding::Down,
                Rounding::Floor,
                Rounding::Ceiling,
                Rounding::ZeroFiveUp,
            ] {
                assert_eq!(
                    D::variance_round(&xs, population, mode).map(bits),
                    variance.variance_round(population, mode).map(bits)
                );
                assert_eq!(
                    D::std_dev_round(&xs, population, mode).map(bits),
                    variance.std_dev_round(population, mode).map(bits)
                );
                assert_eq!(
                    D::covariance_round(&xs, &ys, population, mode).map(bits),
                    cov.covariance_round(population, mode).map(bits)
                );
            }
        }
    }
}

#[test]
fn const_cancellation_and_late_errors() {
    const X: [D; 3] = [D::ONE, D::MIN_POSITIVE_SUBNORMAL, D::ONE];
    const V: Result<D, ConversionError> = D::variance(&X, Population::Entire);
    assert_eq!(
        V.unwrap(),
        "0.2222222222222222222222222222222222".parse::<D>().unwrap()
    );
    let ys = [D::ONE, D::ONE, D::NAN];
    assert_eq!(
        D::covariance(&X, &ys, Population::Sample),
        Err(ConversionError::NonFinite)
    );
    assert_eq!(
        D::covariance(&X, &ys[..2], Population::Sample),
        Err(ConversionError::Invalid)
    );
    let constant = [D::ONE; 3];
    assert!(
        D::covariance(&constant, &X, Population::Entire)
            .unwrap()
            .is_zero()
    );
    assert!(
        D::covariance(&X, &constant, Population::Entire)
            .unwrap()
            .is_zero()
    );
}
