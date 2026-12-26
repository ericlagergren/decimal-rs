//! BID products with short and full coefficients and differing exponents.
use std::{hint::black_box, time::Instant};

use decimal::{Bid32, Bid64, Bid96, Bid128, Bid256, Rounding};

/// Calibrate the batch size, then report the median time per operation.
fn measure<T>(label: &str, f: impl Fn() -> T) {
    let mut n = 1024;
    let mut samples = [0.0; 9];
    for sample in &mut samples {
        loop {
            let start = Instant::now();
            for _ in 0..n {
                black_box(f());
            }
            let ns = start.elapsed().as_nanos();
            if ns >= 3_000_000 {
                *sample = ns as f64 / n as f64;
                break;
            }
            n *= 2;
        }
    }
    samples.sort_by(f64::total_cmp);
    println!("{label} {:.3}", samples[4]);
}

/// Keep one digit before the point, so the full products have the same quantum.
fn full(pattern: &str, digits: usize) -> String {
    let mut s: String = pattern.chars().cycle().take(digits).collect();
    s.insert(1, '.');
    s
}

macro_rules! width {
    ($ty:ident) => {{
        let number = |s| full(s, $ty::DIGITS);
        let x = number("314159265358979");
        let y = number("2718281828459");
        let z = number("432185167");
        let w = number("161803398");
        let distant = format!("{z}e12");
        for (case, a, b, c, d) in [
            ("short", "123.45", "2.50", "462.59", "3.14"),
            ("full", &x, &y, &z, &w),
            ("gap", &x, &y, &distant, &w),
        ] {
            let a = $ty::parse_exact(a)?;
            let b = $ty::parse_exact(b)?;
            let c = $ty::parse_exact(c)?;
            let d = $ty::parse_exact(d)?;
            let label = format!("{}-{case}", stringify!($ty));
            if case != "gap" {
                measure(&format!("{label}-mul"), || black_box(a) * black_box(b));
                measure(&format!("{label}-mul_round"), || {
                    black_box(a).mul_round(black_box(b), black_box(Rounding::HalfEven))
                });
            }
            measure(&format!("{label}-mul_add"), || {
                black_box(a).mul_add(black_box(b), black_box(c))
            });
            measure(&format!("{label}-mul_add_mul"), || {
                black_box(a).mul_add_mul(black_box(b), black_box(c), black_box(d))
            });
            measure(&format!("{label}-mul_sub_mul"), || {
                black_box(a).mul_sub_mul(black_box(b), black_box(c), black_box(d))
            });
        }
    }};
}

fn main() -> Result<(), decimal::ConversionError> {
    println!("case ns/op");
    width!(Bid32);
    width!(Bid64);
    width!(Bid96);
    width!(Bid128);
    width!(Bid256);
    Ok(())
}
