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
    for n in [32usize, 128, 512, 2048, 8192] {
        let a: Decimal = text(n, &mut seed).parse().unwrap();
        let b: Decimal = text(n, &mut seed).parse().unwrap();
        for p in [34, 128] {
            let mut c = Context::new(p).unwrap();
            let (v, t) = timed((12000 / n).clamp(3, 64), || {
                c.div(black_box(&a), black_box(&b))
            });
            println!(
                "rounded,{n},{p},{t:.3},{:x}-{:?}",
                fingerprint(&v),
                c.status()
            );
        }
        for k in [16, 32, 64] {
            let x: Decimal = text(n + k, &mut seed).parse().unwrap();
            let mut c = Context::new(20 * (n + k)).unwrap();
            let reps = (2000 / n).clamp(2, 16);
            let (v, t) = timed(reps, || c.div_int(black_box(&x), black_box(&b)));
            println!(
                "integer,{},{n},{t:.3},{:x}-{:?}",
                n + k,
                fingerprint(&v),
                c.status()
            );
            let ((q, r), t) = timed(reps, || c.div_rem(black_box(&x), black_box(&b)));
            println!(
                "div_rem,{},{n},{t:.3},{:x}-{:x}-{:?}",
                n + k,
                fingerprint(&q),
                fingerprint(&r),
                c.status()
            );
        }
    }
}
