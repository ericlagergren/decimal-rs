//! Median of nine batches of identical inputs, with one warmup.
use core::hint::black_box;
use std::time::Instant;

#[path = "../src/cancel.rs"]
mod kernel;

fn measure<T>(name: &str, mut op: impl FnMut() -> T) {
    let mut times = [0.0; 9];
    let batch = || {
        let start = Instant::now();
        for _ in 0..10_000 {
            black_box(op());
        }
        start.elapsed().as_secs_f64() * 1e5
    };
    let mut batch = batch;
    batch();
    for time in &mut times {
        *time = batch();
    }
    times.sort_by(f64::total_cmp);
    println!("{name}: {:.2} ns/op", times[4]);
}

fn main() {
    measure("cancel/word", || {
        kernel::cancel(black_box(123456789), black_box(987654321))
    });
    measure("cancel/full", || {
        kernel::cancel(black_box(u128::MAX), black_box((1 << 123) - 1))
    });
}
