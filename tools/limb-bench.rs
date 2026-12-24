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
    for n in [
        511usize, 512, 513, 516, 517, 520, 544, 576, 577, 640, 641, 768, 1024, 1039, 1152, 1280,
        1281, 2048, 2077, 4095, 4096, 4097, 4101, 4154, 4352, 4608, 5120, 5121, 6144, 8192, 8307,
        9216, 10240, 10241, 16614,
    ] {
        let x: Decimal = text(n, &mut seed).parse().unwrap();
        let y: Decimal = text(n, &mut seed).parse().unwrap();
        let mut c = Context::new(40 * n).unwrap();
        let (v, t) = timed((4096 / n).max(1), || c.mul(black_box(&x), black_box(&y)));
        println!("mul,{n},{n},{t:.3},{:x}-{:?}", fingerprint(&v), c.status());
    }
}
