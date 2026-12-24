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
    for n in [8usize, 14, 16, 24, 32, 47, 48, 64, 96, 128, 256, 512] {
        let x: Decimal = text(n, &mut seed).parse().unwrap();
        let y: Decimal = text(n, &mut seed).parse().unwrap();
        let a: Decimal = text(n + 8, &mut seed).parse().unwrap();
        let mut cx = Context::new(48 * n).unwrap();
        let (p, t) = timed((200000 / (n * n)).clamp(2, 512), || {
            cx.mul(black_box(&x), black_box(&y))
        });
        println!("mul,{n},{n},{t:.3},{:x}-{:?}", fingerprint(&p), cx.status());
        let ((q, r), t) = timed((5000 / n).clamp(2, 256), || {
            cx.div_rem(black_box(&a), black_box(&y))
        });
        println!(
            "submul,{},{n},{t:.3},{:x}-{:x}-{:?}",
            n + 8,
            fingerprint(&q),
            fingerprint(&r),
            cx.status()
        );
    }
}
