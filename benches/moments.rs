//! Ordinary quotes, large offsets and widely separated exponents.
use std::hint::black_box;

use decimal::{Bid128, ExactCovariance, ExactVariance, Fixed64, Fixed128, Population};

#[path = "batch/measure.rs"]
mod measure;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("operation,rows,median_ns_per_row");
    for n in [8, 1024, 65536] {
        let xs: Vec<_> = (0..n)
            .map(|i| Fixed64::<2>::from_raw(12_345 + (i % 11) as i64))
            .collect();
        let ys: Vec<_> = xs.iter().rev().copied().collect();
        let high: Vec<_> = xs
            .iter()
            .map(|x| Fixed128::<2>::from_raw(i128::MAX - 13000 + i128::from(x.raw())))
            .collect();
        measure::run("variance", n, || {
            black_box(Fixed64::variance(black_box(&xs), Population::Sample)?);
            Ok(())
        })?;
        measure::run("std_dev", n, || {
            black_box(Fixed64::std_dev(black_box(&xs), Population::Sample)?);
            Ok(())
        })?;
        measure::run("covariance", n, || {
            black_box(Fixed64::covariance(
                black_box(&xs),
                black_box(&ys),
                Population::Entire,
            )?);
            Ok(())
        })?;
        measure::run("stream_variance", n, || {
            let mut state = ExactVariance::<Fixed64<2>>::new();
            for &x in black_box(&xs) {
                state.push(x)?;
            }
            black_box(state.variance(Population::Sample)?);
            Ok(())
        })?;
        measure::run("merge_covariance_256", n, || {
            let mut state = ExactCovariance::<Fixed64<2>>::new();
            for (x, y) in black_box(&xs).chunks(256).zip(black_box(&ys).chunks(256)) {
                let mut part = ExactCovariance::<Fixed64<2>>::new();
                for (&a, &b) in x.iter().zip(y) {
                    part.push(a, b)?;
                }
                state.merge(&part)?;
            }
            black_box(state.covariance(Population::Entire)?);
            Ok(())
        })?;
        measure::run("variance_high_offset", n, || {
            black_box(Fixed128::variance(black_box(&high), Population::Sample)?);
            Ok(())
        })?;
    }
    let gap = ["1e-6000", "1", "1e3000"].map(Bid128::parse_exact);
    let [x, y, z] = gap;
    let xs = [x?, y?, z?];
    measure::run("variance_sparse", xs.len(), || {
        let _ = black_box(Bid128::variance(black_box(&xs), Population::Entire)?);
        Ok(())
    })?;
    // Each value fills two columns of its own, so 32 and 64 in all. The first
    // tier holds 16.
    for n in [16, 32] {
        let xs = (0..n)
            .map(|i| Bid128::parse_exact(&format!("1.{i}7e{}", 90 * i)))
            .collect::<Result<Vec<_>, _>>()?;
        measure::run("variance_scattered", xs.len(), || {
            let _ = black_box(Bid128::variance(black_box(&xs), Population::Entire)?);
            Ok(())
        })?;
    }
    Ok(())
}
