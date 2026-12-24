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
    let mut cases = Vec::new();
    for n in [
        16usize, 23, 24, 31, 32, 33, 40, 47, 48, 49, 64, 80, 95, 96, 127, 128, 160, 192, 224, 256,
        320, 448, 512, 640, 768, 1024, 1536, 2048, 2077, 3072, 4096, 4154, 8192,
    ] {
        cases.push(("div_rem", 2 * n, n));
    }
    for m in [128, 1024, 8192] {
        for gap in [8, 15, 16, 24, 31, 32, 33, 64, 96] {
            cases.push(("div_rem", m + gap, m));
        }
    }
    for m in [2048, 2077, 4096, 4154] {
        for n in [5 * m, 9 * m] {
            cases.push(("div_rem", n, m));
        }
    }
    for m in [64, 512, 2048] {
        cases.push(("radix_power", 2 * m, m));
        cases.push(("half_shift", 2 * m, m));
    }
    for (op, n, m) in cases {
        let x: Decimal = text(n, &mut seed).parse().unwrap();
        let digits = match op {
            "radix_power" => format!("1{}", "0".repeat(19 * (m - 1))),
            "half_shift" => text(m / 2, &mut seed) + &"0".repeat(19 * (m / 2)),
            _ => text(m, &mut seed),
        };
        let y: Decimal = digits.parse().unwrap();
        let mut c = Context::new(20 * n).unwrap();
        let ((q, r), t) = timed((250000 / (n * m)).clamp(1, 256), || {
            c.div_rem(black_box(&x), black_box(&y))
        });
        println!(
            "{op},{n},{m},{t:.3},{:x}-{:x}-{:?}",
            fingerprint(&q),
            fingerprint(&r),
            c.status()
        );
    }
}
