//! One driver for both PR revisions. Widths count digits in the selected radix.
use std::{hint::black_box, time::Instant};

use decimal::{binary_probe, decimal_probe};

fn words(n: usize, seed: &mut u64, limit: u64) -> Vec<u64> {
    (0..n)
        .map(|_| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            (u128::from(*seed) % (u128::from(limit) + 1)) as u64
        })
        .collect()
}

fn fingerprint(words: &[u64]) -> u64 {
    words.iter().fold(0u64, |acc, &w| {
        acc.rotate_left(19)
            .wrapping_add(w)
            .wrapping_mul(0x9e3779b97f4a7c15)
    })
}

fn time(n: usize, mut run: impl FnMut()) -> f64 {
    run();
    let repeat = (800_000 / (n * n)).clamp(2, 2048);
    let start = Instant::now();
    for _ in 0..repeat {
        run();
    }
    start.elapsed().as_nanos() as f64 / repeat as f64
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut seed = args[2].parse().unwrap();
    let inverse = args[1] == "inverse" || args[1] == "divide";
    let widths: &[usize] = if inverse {
        &[
            23, 24, 25, 26, 49, 128, 257, 1024, 2048, 2049, 4096, 4097, 8192,
        ]
    } else {
        &[
            31, 32, 33, 39, 40, 41, 47, 48, 49, 63, 64, 65, 127, 128, 129, 159, 160, 161, 191, 192,
            193, 255, 256, 257, 319, 320, 321, 383, 384, 385, 447, 448, 449, 511, 512, 513, 576,
            577, 767, 768, 769, 832, 833, 1024, 4095, 4096, 4097, 4100, 4101, 5120, 8192, 8307,
        ]
    };
    macro_rules! run {
        ($backend:ident,$label:literal,$limit:expr) => {{
            let max = $limit;
            for &n in widths {
                let mut a = words(n, &mut seed, max);
                let b = words(n, &mut seed, max);
                a[n - 1] |= 1;
                let mut s = vec![0; 20 * n + 4];
                if inverse {
                    let mut mu = vec![0; n + 2];
                    let t = time(n, || $backend::invert(black_box(&a), &mut mu, &mut s));
                    println!("{}-inverse,{n},{n},{t:.3},{:x}", $label, fingerprint(&mu));
                    let mut q = vec![0; n];
                    let mut input = words(2 * n, &mut seed, max);
                    input[2 * n - 1] = a[n - 1] - 1;
                    let mut u = vec![0; 2 * n];
                    let t = time(n, || {
                        u.copy_from_slice(black_box(&input));
                        $backend::window(&mut u, &a, &mut q, &mu, &mut s);
                    });
                    println!(
                        "{}-window,{},{n},{t:.3},{:x}-{:x}",
                        $label,
                        2 * n,
                        fingerprint(&q),
                        fingerprint(&u)
                    );
                } else {
                    let mut z = vec![0; 2 * n];
                    let t = time(n, || {
                        $backend::product(&mut z, black_box(&a), black_box(&b), &mut s)
                    });
                    println!("{}-product,{n},{n},{t:.3},{:x}", $label, fingerprint(&z));
                }
            }
        }};
    }
    run!(decimal_probe, "radix", decimal::DecimalUint::RADIX - 1);
    run!(binary_probe, "binary", u64::MAX);
}
