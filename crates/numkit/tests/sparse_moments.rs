//! Thresholds, independent axes, capacity fallback and late failures.
use numkit::{
    Bid128 as D, Bid256, ConversionError, ExactCovariance, ExactVariance, Population, Rounding,
};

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
        let bits = |(v, f): (D, numkit::Status)| (v.to_bits(), f);
        for population in [Population::Entire, Population::Sample] {
            for mode in [
                Rounding::HalfEven,
                Rounding::HalfDown,
                Rounding::HalfCeiling,
                Rounding::HalfFloor,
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

/// Enough occupied positions to fill the held columns, so that later passes
/// have to resume in the middle of either axis. The streams hold every
/// position and never replay the input.
#[test]
fn more_columns_than_one_pass_holds() {
    // Bid128 exponents cover fewer than 700 positions of 18 digits.
    for (n, step) in [(128, 18), (129, 18), (200, 58)] {
        let mut seed = 7u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        // Visit the exponents out of order and repeat some of them with the
        // other sign, which cancels whole positions.
        let mut xs: Vec<D> = Vec::new();
        for i in 0..n {
            let m = next() as i64;
            let e = (i * 89 % n) * step - 5900;
            xs.push(format!("{m}e{e}").parse().unwrap());
            if i % 7 == 0 {
                xs.push(format!("{}e{e}", -i128::from(m)).parse().unwrap());
            }
        }
        let ys: Vec<D> = xs
            .iter()
            .enumerate()
            .map(|(i, &x)| if i % 3 == 0 { D::ONE } else { -x })
            .rev()
            .collect();
        let mut variance = Box::new(ExactVariance::<D, 900>::new());
        let mut cov = Box::new(ExactCovariance::<D, 900>::new());
        for (&x, &y) in xs.iter().zip(&ys) {
            variance.push(x).unwrap();
            cov.push(x, y).unwrap();
        }
        for mode in [Rounding::HalfEven, Rounding::Floor, Rounding::Up] {
            let p = Population::Sample;
            assert_eq!(
                D::variance_round(&xs, p, mode),
                variance.variance_round(p, mode),
                "{n} {step}"
            );
            assert_eq!(
                D::covariance_round(&xs, &ys, p, mode),
                cov.covariance_round(p, mode),
                "{n} {step}"
            );
        }
    }
}

/// One position more than a pass holds, with each of them arriving last.
#[test]
fn late_columns() {
    let value = |k: i64| {
        let m = 700_000_000_000_000_001 + 1_234_567 * k;
        format!("{m}e{}", 18 * (k - 200)).parse::<D>().unwrap()
    };
    for late in [0, 1, 127, 128] {
        let mut xs: Vec<D> = (0..129).filter(|&k| k != late).map(value).collect();
        xs.push(value(late));
        // Every column cancels if the other series is constant.
        let ones = vec![D::ONE; xs.len()];
        let zero = D::covariance_round(&xs, &ones, Population::Entire, Rounding::Up);
        assert!(zero.unwrap().0.is_zero(), "{late}");
        let mut variance = Box::new(ExactVariance::<D, 600>::new());
        for &x in &xs {
            variance.push(x).unwrap();
        }
        for mode in [Rounding::HalfEven, Rounding::Down] {
            let p = Population::Entire;
            assert_eq!(
                D::variance_round(&xs, p, mode),
                variance.variance_round(p, mode),
                "{late}"
            );
        }
    }
}

/// Independent axes have a covariance of exactly zero, so every product of
/// two columns has to cancel, over any number of passes.
#[test]
fn independent_axes_cancel() {
    let value = |k: i64| {
        let m = 700_000_000_000_000_001 + 1_234_567 * k;
        format!("{m}e{}", 18 * (k - 300)).parse::<D>().unwrap()
    };
    for rows in [[0, 300], [150, 600]] {
        for columns in [129, 260] {
            let (mut xs, mut ys) = (Vec::new(), Vec::new());
            for i in rows {
                for j in 0..columns {
                    xs.push(value(i));
                    // The gap keeps output windows out of step with passes.
                    let k = j * 89 % columns;
                    ys.push(value(if k == 0 { 0 } else { k + 20 }));
                }
            }
            for (xs, ys) in [(&xs, &ys), (&ys, &xs)] {
                let z = D::covariance_round(xs, ys, Population::Entire, Rounding::Up);
                assert!(z.unwrap().0.is_zero(), "{rows:?} {columns}");
            }
        }
    }
}

/// These took more than a second for a hundred values, and hours for a
/// thousand, while each pair of positions scanned the slices again.
#[test]
fn many_distant_exponents() {
    let xs: Vec<Bid256> = (0..150)
        .map(|i| format!("1e{}", 400 * i).parse().unwrap())
        .collect();
    // The largest square leaves 149/150² = 0.0066222... in its units. The
    // other terms are at least 399 digits lower.
    let expected = |last| {
        format!("6.6{}{last}e119197", "2".repeat(67))
            .parse::<Bid256>()
            .unwrap()
    };
    for (mode, last) in [
        (Rounding::Down, 2),
        (Rounding::HalfEven, 2),
        (Rounding::Up, 3),
    ] {
        let (v, _) = Bid256::variance_round(&xs, Population::Entire, mode).unwrap();
        assert_eq!(v, expected(last));
        let (v, _) = Bid256::covariance_round(&xs, &xs, Population::Entire, mode).unwrap();
        assert_eq!(v, expected(last));
    }
}
