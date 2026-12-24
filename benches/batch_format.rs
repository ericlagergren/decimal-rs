//! Compare packed output to scalar Display into a reused string.
use std::{fmt::Write, hint::black_box};

use decimal::{Fixed64, batch};

#[path = "batch/measure.rs"]
mod measure;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("operation,rows,median_ns_per_row");
    for n in [7, 1024, 65537] {
        let input: Vec<_> = (0..n)
            .map(|i| Fixed64::<2>::from_raw(i as i64 - 923))
            .collect();
        let mut bytes = vec![0; n * 16];
        let mut offsets = vec![0; n + 1];
        let mut text = String::with_capacity(bytes.len());
        let mut ends = vec![0; n + 1];
        measure::run("scalar_format", n, || {
            text.clear();
            for (value, end) in black_box(&input).iter().zip(ends.iter_mut().skip(1)) {
                write!(text, "{value}")?;
                *end = text.len();
            }
            black_box((&text, &ends));
            Ok(())
        })?;
        measure::run("batch_format", n, || {
            batch::format(black_box(&input), &mut bytes, &mut offsets)?;
            black_box((&bytes, &offsets));
            Ok(())
        })?;
        assert_eq!(bytes.get(..text.len()), Some(text.as_bytes()));
        assert_eq!(offsets, ends);
    }
    Ok(())
}
