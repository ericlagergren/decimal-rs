//! Focused public API comparison against the immediate PR parent. Widths count 19-digit words.
use std::{hint::black_box, time::Instant};

use decimal::{Context, Decimal};

fn text(n: usize, s: &mut u64) -> String {
    (0..19 * n)
        .map(|_| {
            *s ^= *s << 13;
            *s ^= *s >> 7;
            *s ^= *s << 17;
            char::from(b'1' + (*s % 9) as u8)
        })
        .collect()
}

fn timed<T>(n: usize, mut f: impl FnMut() -> T) -> (T, f64) {
    let result = black_box(f());
    let start = Instant::now();
    for _ in 0..n {
        let _ = black_box(f());
    }
    (result, start.elapsed().as_nanos() as f64 / n as f64)
}

fn fingerprint(x: &Decimal) -> u64 {
    x.coefficient().iter_u64_digits().fold(
        x.exponent() as u64 ^ x.is_sign_negative() as u64,
        |h, v| {
            h.rotate_left(17)
                .wrapping_add(v)
                .wrapping_mul(0x9e3779b97f4a7c15)
        },
    )
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut seed = args[2].parse().unwrap();
    for n in [2usize, 3, 8, 16, 64, 128, 512, 2048, 8192] {
        let digits = text(n, &mut seed);
        let a: Decimal = digits.parse().unwrap();
        let b: Decimal = text(n, &mut seed).parse().unwrap();
        let high: Decimal = "9".repeat(19 * n).parse().unwrap();
        let mut cx = Context::new(20 * n).unwrap();
        let reps = (100000 / n).clamp(10, 1024);
        let (v, t) = timed(reps, || cx.add(black_box(&a), black_box(&b)));
        println!("add,{n},{n},{t:.3},{:x}", fingerprint(&v));
        let (v, t) = timed(reps, || cx.sub(black_box(&a), black_box(&b)));
        println!("sub,{n},{n},{t:.3},{:x}", fingerprint(&v));
        let (v, t) = timed(reps, || cx.add(black_box(&high), black_box(&Decimal::ONE)));
        println!("propagate,{n},1,{t:.3},{:x}", fingerprint(&v));
    }
}
