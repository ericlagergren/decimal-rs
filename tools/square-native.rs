//! Native square benchmarks. The sibling script adds a temporary slice adapter.
use std::{hint::black_box, time::Instant};

use decimal::{Context, Decimal, square_probe};

fn measure<T>(n: usize, mut f: impl FnMut() -> T) -> (T, f64) {
    let value = black_box(f());
    let reps = (500_000 / (n * n)).clamp(2, 1024);
    let start = Instant::now();
    for _ in 0..reps {
        black_box(f());
    }
    (value, start.elapsed().as_nanos() as f64 / reps as f64)
}

fn hash(words: impl IntoIterator<Item = u64>) -> u64 {
    words.into_iter().fold(0u64, |a, b| {
        a.rotate_left(23)
            .wrapping_add(b)
            .wrapping_mul(0x9e3779b97f4a7c15)
    })
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let mut seed = args[2].parse::<u64>().unwrap();
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let widths: &[usize] = &[
        2, 3, 4, 8, 12, 13, 14, 15, 16, 20, 24, 28, 31, 32, 33, 39, 40, 41, 47, 48, 49, 56, 63, 64,
        65, 72, 80, 96, 127, 128, 129, 159, 160, 161, 191, 192, 193, 255, 256, 257, 319, 320, 321,
        383, 384, 385, 447, 448, 449, 511, 512, 513, 575, 576, 577, 639, 640, 641, 767, 768, 769,
        831, 832, 833, 1023, 1024, 1025, 1280, 1281, 2048, 4096, 4097,
    ];
    for &n in widths {
        let mut words = || {
            (0..n)
                .map(|_| 1 + next() % 9_999_999_999_999_999_999)
                .collect::<Vec<_>>()
        };
        let a = words();
        let b = words();
        let mut z = vec![0; 2 * n];
        let mut s = vec![0; square_probe::space_for(n)];
        let (_, ns) = measure(n, || square_probe::square(&mut z, black_box(&a), &mut s));
        println!("square,{n},{n},{ns:.3},{:x}", hash(z.iter().copied()));
        let mut scratch = vec![0; 16 * n];
        square_probe::product(&mut z, &a, &a, &mut scratch);
        let mut check = vec![0; 2 * n];
        square_probe::square(&mut check, &a, &mut s);
        assert_eq!(z, check);
        let (_, ns) = measure(n, || {
            square_probe::product(&mut z, black_box(&a), black_box(&b), &mut scratch)
        });
        println!("control,{n},{n},{ns:.3},{:x}", hash(z));
    }
    for n in [
        8usize, 16, 32, 48, 64, 96, 128, 160, 256, 320, 384, 512, 576, 641, 768, 833, 1024, 2048,
    ] {
        let mut input = || {
            (0..19 * n)
                .map(|_| char::from(b'1' + (next() % 9) as u8))
                .collect::<String>()
        };
        let digits = input();
        let x: Decimal = digits.parse().unwrap();
        let y: Decimal = input().parse().unwrap();
        let two = Decimal::from(2u32);
        let mut cx = Context::new(38 * n).unwrap();
        let sq = cx.mul(&x, &x);
        let mut root = Context::new(19 * n).unwrap();
        let shifted: Decimal = format!("{digits}e2097153").parse().unwrap();
        let mut rem = Context::new(2_200_000).unwrap();
        macro_rules! run {
            ($tag:literal,$context:ident,$scale:expr,$op:expr) => {{
                let (r, ns) = measure(n * $scale, || $op);
                assert!(r.is_finite());
                println!(
                    "{},{n},{n},{ns:.3},{:x}-{}-{}-{:?}",
                    $tag,
                    hash(r.coefficient().iter_u64_digits()),
                    r.exponent(),
                    r.is_sign_negative(),
                    $context.status()
                );
                r
            }};
        }
        assert_eq!(run!("pow2", cx, 1, cx.pow(black_box(&x), &two)), sq);
        assert_eq!(run!("sqrt", root, 2, root.sqrt(black_box(&sq))), x);
        if n <= 833 {
            let _ = run!("residue", rem, 12, rem.rem(black_box(&shifted), &y));
        }
        let _ = run!("mul", cx, 1, cx.mul(black_box(&x), &y));
    }
}
