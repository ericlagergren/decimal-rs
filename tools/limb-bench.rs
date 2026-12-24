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
    for n in [2usize, 3, 4, 5, 8, 16, 32, 128, 512, 2048, 4096] {
        let x: Decimal = text(n, &mut seed).parse().unwrap();
        let mut c = Context::new(40 * n).unwrap();
        let square = c.mul(&x, &x);
        let mut c = Context::new(19 * n).unwrap();
        let (v, t) = timed((10000 / n / n).clamp(1, 128), || c.sqrt(black_box(&square)));
        assert_eq!(v, x);
        println!(
            "square,{},{n},{t:.3},{:x}-{:?}",
            n * 2,
            fingerprint(&v),
            c.status()
        );
        let mut c = Context::new((19 * n).div_ceil(2)).unwrap();
        let (v, t) = timed((10000 / n / n).clamp(1, 128), || c.sqrt(black_box(&x)));
        println!("sqrt,{n},0,{t:.3},{:x}-{:?}", fingerprint(&v), c.status());
    }
}
