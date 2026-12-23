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
    sample("64/2/3/5/mul", || {
        black_box(Fixed64::<2>::from_raw(-12345)).checked_mul_to::<3, 5>(
            black_box(Fixed64::<3>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
    sample("64/2/3/-1/div", || {
        black_box(Fixed64::<2>::from_raw(-12345)).checked_div_to::<3, -1>(
            black_box(Fixed64::<3>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
    sample("128/-3/3/0/mul", || {
        black_box(Fixed128::<-3>::from_raw(-12345)).checked_mul_to::<3, 0>(
            black_box(Fixed128::<3>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
    sample("128/3/-3/6/div", || {
        black_box(Fixed128::<3>::from_raw(-12345)).checked_div_to::<-3, 6>(
            black_box(Fixed128::<-3>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
    sample("64/2/3/2/mul", || {
        black_box(Fixed64::<2>::from_raw(-12345)).checked_mul_to::<3, 2>(
            black_box(Fixed64::<3>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
    sample("64/2/3/2/div", || {
        black_box(Fixed64::<2>::from_raw(-12345)).checked_div_to::<3, 2>(
            black_box(Fixed64::<3>::from_raw(37)),
            black_box(Rounding::HalfEven),
        )
    });
}
