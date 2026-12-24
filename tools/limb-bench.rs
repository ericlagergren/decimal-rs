//! Focused public API comparison against the immediate PR parent. Widths count 19-digit words.
use std::{hint::black_box, time::Instant};

use decimal::Decimal;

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
    for n in [64usize, 256, 1024, 4096, 16384, 65536] {
        let x: Decimal = text(1, &mut seed).parse().unwrap();
        for p in [2u8, 5u8] {
            let power = decimal::BigUint::from(p).pow(n as u32);
            let y = Decimal::from(power);
            let (v, t) = timed((65536 / n).clamp(1, 96), || {
                black_box(&x).checked_div_exact(black_box(&y)).unwrap()
            });
            println!("power{p},{n},0,{t:.3},{:x}", fingerprint(&v));
        }
        let y = Decimal::from((decimal::BigUint::from(1u8) << n) * 7u8);
        let (v, t) = timed((65536 / n).clamp(1, 96), || {
            Decimal::ONE.checked_div_exact(black_box(&y)).unwrap_err()
        });
        println!("repeat,{n},0,{t:.3},{v:?}");
    }
}
