//! Compare identical scalar and batch operations in caller-owned storage.
use std::hint::black_box;

use decimal::{Fixed64, Rounding};

mod measure;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("operation,rows,median_ns_per_row");
    for n in [7, 1024, 65537] {
        let a: Vec<_> = (0..n)
            .map(|i| Fixed64::<3>::from_raw(i as i64 - 345))
            .collect();
        let b = vec![Fixed64::<2>::from_raw(123); n];
        let mut out = vec![Fixed64::<2>::ZERO; n];
        let mut expected = out.clone();
        let mode = Rounding::HalfEven;
        measure::run("scalar_mul_to", n, || {
            for ((x, y), slot) in black_box(&a).iter().zip(black_box(&b)).zip(&mut expected) {
                *slot = x.checked_mul_to(*y, mode)?;
            }
            black_box(&expected);
            Ok(())
        })?;
        measure::run("batch_mul_to", n, || {
            Fixed64::batch_mul_to(black_box(&a), black_box(&b), &mut out, mode)?;
            black_box(&out);
            Ok(())
        })?;
        assert_eq!(out, expected);
        measure::run("scalar_add", n, || {
            for ((x, y), slot) in black_box(&b).iter().zip(black_box(&b)).zip(&mut expected) {
                *slot = x.checked_add(*y)?;
            }
            black_box(&expected);
            Ok(())
        })?;
        measure::run("batch_add", n, || {
            Fixed64::batch_add(black_box(&b), black_box(&b), &mut out)?;
            black_box(&out);
            Ok(())
        })?;
        assert_eq!(out, expected);
    }
    Ok(())
}
