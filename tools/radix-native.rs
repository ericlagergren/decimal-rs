//! Same driver on the parent revision and candidate. Sizes count decimal words.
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
    let wide = args[1] == "large";
    let sizes: &[usize] = if wide {
        &[64, 160, 320, 448, 512, 513, 1024, 2048, 4096, 4097, 8192]
    } else {
        &[1, 2, 3, 8, 32, 128, 512, 1024, 2048]
    };
    for &n in sizes {
        let digits = text(n, &mut seed);
        let x: Decimal = digits.parse().unwrap();
        let y: Decimal = text(n, &mut seed).parse().unwrap();
        let mut cx = Context::new(40 * n).unwrap();
        let reps = (100000 / (n * n)).clamp(1, 256);
        if !wide {
            let binary = x.coefficient();
            let (value, ns) = timed(reps, || black_box(&digits).parse::<Decimal>().unwrap());
            assert_eq!(value.coefficient(), binary);
            println!("parse,{n},0,{ns:.3},{}", fingerprint(&value));
            let (string, ns) = timed(reps, || black_box(&x).to_string());
            assert_eq!(string, digits);
            println!("format,{n},0,{ns:.3},{}", string.len());
            let (value, ns) = timed(reps, || {
                Decimal::from_parts(false, black_box(&binary).clone(), 0).unwrap()
            });
            assert_eq!(value, x);
            println!("from_parts,{n},0,{ns:.3},{}", fingerprint(&value));
            let (value, ns) = timed(reps, || black_box(&x).coefficient());
            assert_eq!(value, binary);
            println!("coefficient,{n},0,{ns:.3},{}", value.bits());
            let (value, ns) = timed(reps, || cx.add(black_box(&x), black_box(&y)));
            println!("add,{n},{n},{ns:.3},{}", fingerprint(&value));
            let mut short = Context::new(34).unwrap();
            let (value, ns) = timed(reps, || short.round(black_box(&x)));
            println!(
                "round,{n},34,{ns:.3},{:x}-{:?}",
                fingerprint(&value),
                short.status()
            );
        }
        let (value, ns) = timed(reps, || cx.mul(black_box(&x), black_box(&y)));
        println!(
            "mul,{n},{n},{ns:.3},{:x}-{:?}",
            fingerprint(&value),
            cx.status()
        );
        let mut div = Context::new(19 * n).unwrap();
        let (value, ns) = timed(reps, || div.div(black_box(&x), black_box(&y)));
        println!(
            "div,{n},{n},{ns:.3},{:x}-{:?}",
            fingerprint(&value),
            div.status()
        );
        let mut widths = vec![2 * n];
        if n >= 128 {
            widths.push(n + 64);
        }
        if wide && matches!(n, 2048 | 4096) {
            widths.extend([5 * n, 13 * n]);
        }
        for m in widths {
            let a: Decimal = text(m, &mut seed).parse().unwrap();
            let mut div = Context::new(20 * m).unwrap();
            let ((q, r), ns) = timed(reps, || div.div_rem(black_box(&a), black_box(&y)));
            println!(
                "div_rem,{m},{n},{ns:.3},{:x}-{:x}-{:?}",
                fingerprint(&q),
                fingerprint(&r),
                div.status()
            );
        }
    }
}
