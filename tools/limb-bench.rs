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
    for n in [1usize, 2, 3, 4, 5, 8, 16, 64, 128, 256, 512] {
        let x: Decimal = text(n, &mut seed).parse().unwrap();
        let mut c = Context::new((19 * n).div_ceil(2)).unwrap();
        let (v, t) = timed((16384 / n / n).clamp(2, 256), || c.sqrt(black_box(&x)));
        println!("sqrt,{n},0,{t:.3},{:x}-{:?}", fingerprint(&v), c.status());
        let (v, t) = timed((16384 / n).clamp(2, 512), || black_box(&x).to_string());
        println!("format,{n},0,{t:.3},{}", v.len());
        let a: Decimal = text(n + 8, &mut seed).parse().unwrap();
        let mut c = Context::new(200 * n).unwrap();
        let ((q, r), t) = timed((5000 / n).clamp(2, 256), || {
            c.div_rem(black_box(&a), black_box(&x))
        });
        println!(
            "submul,{},{n},{t:.3},{:x}-{:x}-{:?}",
            n + 8,
            fingerprint(&q),
            fingerprint(&r),
            c.status()
        );
    }
    for n in [64usize, 1024, 16384, 65536] {
        for p in [1u8, 7, 13, 31] {
            let y = Decimal::from((decimal::BigUint::from(1u8) << n) * p);
            let (v, t) = timed((65536 / n).clamp(2, 128), || {
                Decimal::ONE.checked_div_exact(black_box(&y))
            });
            let hash = v.as_ref().map(fingerprint);
            println!("factor,{n},{p},{t:.3},{hash:?}");
        }
    }
}
