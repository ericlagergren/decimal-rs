//! Standalone consumer. Build against each release rlib with rustc -O --edition=2024.
use std::{hint::black_box, time::Instant};

use decimal::{Fixed64, Fixed128, Rounding};

fn sample<T>(label: &str, f: impl Fn() -> T) {
    let mut n = 1024;
    loop {
        let start = Instant::now();
        for _ in 0..n {
            let _ = black_box(f());
        }
        let ns = start.elapsed().as_nanos();
        if ns >= 5_000_000 {
            println!("{label},{n},{ns}");
            break;
        }
        n *= 2;
    }
}

fn main() {
    sample("64/0/0/0/mul", || {
        black_box(Fixed64::<0>::from_raw(-12345)).checked_mul(
            black_box(Fixed64::<0>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
    sample("128/0/0/0/mul", || {
        black_box(Fixed128::<0>::from_raw(-12345)).checked_mul(
            black_box(Fixed128::<0>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
    sample("32/19/19/19/mul", || {
        black_box(decimal::Fixed32::<19>::from_raw(-12345)).checked_mul(
            black_box(decimal::Fixed32::<19>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
    sample("64/39/39/39/mul", || {
        black_box(Fixed64::<39>::from_raw(-12345)).checked_mul(
            black_box(Fixed64::<39>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
    sample("128/77/77/77/mul", || {
        black_box(Fixed128::<77>::from_raw(-12345)).checked_mul(
            black_box(Fixed128::<77>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
    sample("64/-19/-19/-19/mul", || {
        black_box(Fixed64::<-19>::from_raw(-12345)).checked_mul(
            black_box(Fixed64::<-19>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
    sample("64/2/2/2/mul", || {
        black_box(Fixed64::<2>::from_raw(-12345)).checked_mul(
            black_box(Fixed64::<2>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
}
