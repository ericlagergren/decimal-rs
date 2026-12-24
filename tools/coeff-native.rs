//! Public-API driver. Compile this same file against both revisions.
use std::{hint::black_box, time::Instant};

use decimal::{BigUint, Context, Decimal};

fn input(n: usize, seed: &mut u64) -> Decimal {
    let mut words: Vec<u32> = (0..n * 2)
        .map(|_| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            *seed as u32
        })
        .collect();
    words[2 * n - 1] |= 1 << 31;
    words[0] |= 1;
    Decimal::from_parts(false, BigUint::new(words), 0).unwrap()
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut seed = args[2].parse::<u64>().unwrap();
    let cases: Vec<_> = match args[1].as_str() {
        "mul" => [
            2, 8, 64, 128, 192, 256, 320, 512, 768, 1024, 1536, 2048, 3072, 4096, 4097, 5120, 6144,
            8192, 8193, 12288, 16384, 32768,
        ]
        .into_iter()
        .map(|n| ("mul", n, n))
        .chain([
            ("mul", 1024, 1000),
            ("mul", 8192, 8000),
            ("mul", 4096, 1024),
        ])
        .collect(),
        "divide" => [
            8, 64, 128, 256, 384, 512, 768, 1024, 1536, 2048, 3072, 4096, 4097, 8192,
        ]
        .into_iter()
        .map(|n| ("div_rem", 2 * n, n))
        .chain([
            ("div_rem", 4097, 4096),
            ("div_rem", 4160, 4096),
            ("div_rem", 4352, 4096),
            ("div_rem", 4608, 4096),
            ("div_rem", 5120, 4096),
            ("div_rem", 6144, 4096),
            ("div", 1024, 1024),
            ("div", 4096, 4096),
        ])
        .collect(),
        "inverse" => [1024, 2048, 4096, 4097, 6144, 8192, 16384]
            .into_iter()
            .flat_map(|n| [1, 4, 12].map(|b| ("div_rem", (1 + b) * n, n)))
            .collect(),
        _ => panic!("unknown suite"),
    };
    for (op, n, m) in cases {
        let x = input(n, &mut seed);
        let y = input(m, &mut seed);
        let mut ctx = Context::new(if op == "div" { 19 * m } else { 20 * (m + n) }).unwrap();
        let mut run = || match op {
            "mul" => (ctx.mul(black_box(&x), black_box(&y)), Decimal::ZERO),
            "div" => (ctx.div(black_box(&x), black_box(&y)), Decimal::ZERO),
            _ => ctx.div_rem(black_box(&x), black_box(&y)),
        };
        let repeat = (1600000 / (n * m)).clamp(1, 1024);
        let (a, b) = run();
        let now = Instant::now();
        for _ in 0..repeat {
            let _ = black_box(run());
        }
        let nanos = now.elapsed().as_nanos() as f64 / repeat as f64;
        // Include both complete magnitudes, signs, exponents and status in the check.
        let hash = |d: &Decimal| {
            d.coefficient().iter_u64_digits().fold(
                d.exponent() as u64 ^ d.is_sign_negative() as u64,
                |h, v| {
                    h.rotate_left(19)
                        .wrapping_add(v)
                        .wrapping_mul(0x9e3779b97f4a7c15)
                },
            )
        };
        println!(
            "{op},{n},{m},{nanos:.2},{:x}-{:x}-{:?}",
            hash(&a),
            hash(&b),
            ctx.status()
        );
    }
}
