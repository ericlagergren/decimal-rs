//! Time borrowed fields with the same exactness policy in both loops.
use std::hint::black_box;

use decimal::Fixed64;

#[path = "batch/measure.rs"]
mod measure;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    type T = Fixed64<2>;
    println!("operation,rows,median_ns_per_row");
    let fields = [
        "-4.75",
        "17",
        "000.100",
        "7.125e1",
        "0",
        "67e-2",
        "9230001.56",
    ];
    for n in [7, 1024, 65537] {
        let input: Vec<_> = fields.into_iter().cycle().take(n).collect();
        let mut out = vec![T::ZERO; n];
        let mut expected = out.clone();
        measure::run("scalar_parse_exact", n, || {
            for (field, slot) in black_box(&input).iter().zip(&mut expected) {
                *slot = T::parse_exact(field)?;
            }
            black_box(&expected);
            Ok(())
        })?;
        measure::run("batch_parse_exact", n, || {
            T::batch_parse_exact(black_box(&input), &mut out)?;
            black_box(&out);
            Ok(())
        })?;
        assert_eq!(out, expected);
    }
    Ok(())
}
