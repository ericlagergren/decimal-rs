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
    for n in [3usize, 16, 128, 512, 2048] {
        let digits = text(n, &mut seed);
        let x: Decimal = format!("{digits}e-{}", n * 9).parse().unwrap();
        let mut c = Context::new(n * 10).unwrap();
        let reps = (8000 / n / n).clamp(2, 128);
        let ((a, b), t) = timed(reps, || black_box(&x).split().unwrap());
        println!(
            "split,{n},0,{t:.3},{:x}-{:x}",
            fingerprint(&a),
            fingerprint(&b)
        );
        let (v, t) = timed(reps, || {
            c.rotate(black_box(&x), black_box(&Decimal::from(17)))
        });
        println!(
            "rotate,{n},17,{t:.3},{:x}-{:?}",
            fingerprint(&v),
            c.status()
        );
        if n <= 512 {
            let mut full = Context::new(n * 80).unwrap();
            let (v, t) = timed(reps, || {
                full.pow(black_box(&x), black_box(&Decimal::from(3)))
            });
            println!(
                "cube,{n},3,{t:.3},{:x}-{:?}",
                fingerprint(&v),
                full.status()
            );
        }
    }
}
