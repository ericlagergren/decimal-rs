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
    if args[1] == "choose" {
        println!("n,trial,leaf_ns,kar_ns,toom_ns,ntt_ns");
        for trial in 0..20 {
            for n in [
                40, 48, 56, 64, 72, 80, 88, 96, 112, 128, 144, 160, 192, 224, 256, 288, 320, 352,
                383, 384, 400, 448, 480, 511, 512, 513, 544, 576, 577, 608, 640, 641, 704, 768,
                800, 832, 833, 896, 960, 1024, 1025, 1280, 1281, 1536, 1792, 2048,
            ] {
                let a: Vec<_> = (0..n)
                    .map(|_| next() % 10_000_000_000_000_000_000)
                    .collect();
                let mut z = vec![0; 2 * n];
                let mut want = vec![0; 2 * n];
                let mut scratch = vec![0; 16 * n];
                square_probe::product(&mut want, &a, &a, &mut scratch);
                let mut times = [0.0; 4];
                for slot in 0..4 {
                    let kind = (slot + trial) % 4;
                    if kind == 0 && n > 384 || kind == 3 && n < 320 {
                        continue;
                    }
                    let (_, ns) = measure(n, || {
                        decimal::force(kind as u8, &mut z, black_box(&a), &mut scratch)
                    });
                    assert_eq!(z, want);
                    times[kind] = ns;
                }
                println!(
                    "{n},{trial},{},{},{},{}",
                    times[0], times[1], times[2], times[3]
                );
            }
        }
        return;
    }
    let widths: &[usize] = &[
        2, 3, 4, 8, 12, 13, 14, 15, 16, 20, 24, 28, 31, 32, 33, 39, 40, 41, 47, 48, 49, 56, 63, 64,
        65, 72, 79, 80, 81, 88, 95, 96, 97, 111, 112, 113, 127, 128, 129, 143, 144, 145, 159, 160,
        161, 191, 192, 193, 223, 224, 225, 255, 256, 257, 287, 288, 289, 319, 320, 321, 351, 352,
        353, 383, 384, 385, 447, 448, 449, 511, 512, 513, 575, 576, 577, 639, 640, 641, 767, 768,
        769, 831, 832, 833, 895, 896, 897, 959, 960, 961, 1023, 1024, 1025, 1279, 1280, 1281, 1535,
        1536, 1537, 2048, 4096, 4097,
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

    for n in [
        128usize, 4095, 4096, 4097, 4100, 4101, 5119, 5120, 5121, 6143, 6144, 6145, 8192, 8193,
    ] {
        let x = decimal::BigUint::new((0..2 * n).map(|_| next() as u32 | 1).collect());
        let (v, ns) = measure(n, || decimal::binary_square(black_box(&x)));
        assert_eq!(v, &x * &x);
        println!("binary,{n},{n},{ns:.3},{:x}", hash(v.iter_u64_digits()));
    }
}
