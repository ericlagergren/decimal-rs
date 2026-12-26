//! Standalone comparison of the concrete bounded math kernels.
use std::{hint::black_box, time::Instant};

use numkit::{Bid128, Bid256, Fixed128, Numeric, Rounding};
fn sample<T>(name: &str, mut f: impl FnMut() -> T) {
    let mut samples = [0.; 9];
    for t in &mut samples {
        let start = Instant::now();
        for _ in 0..500 {
            black_box(f());
        }
        *t = start.elapsed().as_nanos() as f64 / 500.;
    }
    samples.sort_unstable_by(f64::total_cmp);
    println!("{name} {:.1}", samples[4]);
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    macro_rules! measure {
        ($t:ty) => {{
            let x = "1.987654321".parse::<$t>()?;
            let y = "0.718281828".parse::<$t>()?;
            sample(concat!(stringify!($t), " powi"), || {
                black_box(x).try_powi(black_box(-3))
            });
            sample(concat!(stringify!($t), " pow"), || {
                black_box(x).try_pow(black_box(&y))
            });
            sample(concat!(stringify!($t), " log"), || {
                black_box(x).try_log(black_box(&y))
            });
            sample(concat!(stringify!($t), " exp"), || black_box(x).try_exp());
            sample(concat!(stringify!($t), " ln"), || black_box(x).try_ln());
            sample(concat!(stringify!($t), " exp2"), || black_box(y).try_exp2());
            sample(concat!(stringify!($t), " log2"), || black_box(y).try_log2());
            sample(concat!(stringify!($t), " sinh"), || black_box(x).try_sinh());
            sample(concat!(stringify!($t), " acosh"), || {
                black_box(x).try_acosh()
            });
            sample(concat!(stringify!($t), " asin"), || black_box(y).try_asin());
            sample(concat!(stringify!($t), " atan2"), || {
                black_box(y).try_atan2(black_box(&x))
            });
            sample(concat!(stringify!($t), " atanh"), || {
                black_box(y).try_atanh()
            });
            sample(concat!(stringify!($t), " sin"), || black_box(y).try_sin());
            sample(concat!(stringify!($t), " sin_cos"), || {
                black_box(x).try_sin_cos()
            });
            sample(concat!(stringify!($t), " tan"), || black_box(y).try_tan());
            sample(concat!(stringify!($t), " sin_pi"), || {
                black_box(y).try_sin_pi()
            });
        }};
    }
    for input in ["0.5", "7.999969482421875", "8", "10", "-1.5"] {
        let x = input.parse::<Bid128>()?;
        sample(&format!("Bid128 erfc {input}"), || black_box(x).try_erfc());
        sample(&format!("Bid128 gamma {input}"), || {
            black_box(x).try_gamma()
        });
    }
    // Measure early returns separately from the continued fraction.
    for input in ["0", "inf", "-18", "100000", "1e7"] {
        let x = input.parse::<Bid128>()?;
        sample(&format!("Bid128 erfc {input}"), || black_box(x).try_erfc());
    }
    // Same inputs and guard precision, with each divider forced at runtime.
    for input in [
        "7.999969482421875",
        "8",
        "10",
        "12",
        "16",
        "24",
        "32",
        "63.999",
        "64",
        "100",
    ] {
        let x = input.parse::<Bid256>()?;
        sample(&format!("Bid256 erfc {input}"), || black_box(x).try_erfc());
        sample(&format!("Bid256 const erfc {input}"), || {
            black_box(x).const_try_erfc()
        });
    }
    for (input, n) in [
        ("1.987654321", 2),
        ("2", 200),
        ("3", 201),
        ("1234567890123456789012345678901234", 4),
        ("1.1234567890123456789012345678901234567890123456789", 3),
        ("10", 153),
    ] {
        let x = input.parse::<Bid256>()?;
        sample(&format!("Bid256 {input}^{n}"), || {
            black_box(x).try_powi(black_box(n))
        });
    }
    // Parse outside the samples. Include dense coefficients for the cost
    // of rejecting the nearby-base path before falling back to logarithms.
    for (label, input, exponent) in [
        (
            "below three",
            "2.99999999999999999999999999999999999999999999999999999999999999996",
            "8",
        ),
        (
            "near midpoint",
            "3.00000000000000000000000000000000000000000000000000000000000000000005",
            "5",
        ),
        (
            "fractional",
            "4.00000000000000000000000000000000000000000000000000000000000000000001",
            "1.5",
        ),
        (
            "reciprocal",
            "0.6000000000000000000000000000000000000000000000000000000000000000000002",
            "-3",
        ),
        (
            "dense",
            "3.141592653589793238462643383279502884197169399375105820974944592307816",
            "5",
        ),
        (
            "dense negative exponent",
            "2.718281828459045235360287471352662497757247093699959574966967627724076",
            "-3",
        ),
        (
            "dense fractional",
            "1.414213562373095048801688724209698078569671875376948073176679737990732",
            "1.5",
        ),
        (
            "dense 50",
            "7.7846256170344965718192603712138954391162354938415",
            "7",
        ),
        ("dense 34", "1.234567891234567891234567891234567", "7"),
    ] {
        let x = Bid256::parse_exact(input)?;
        let y = Bid256::parse_exact(exponent)?;
        sample(&format!("Bid256 pow_round {label}"), || {
            black_box(x).pow_round(black_box(y), Rounding::Ceiling)
        });
    }
    measure!(Bid128);
    measure!(Fixed128<12>);
    measure!(Numeric<50,12>);
    Ok(())
}
