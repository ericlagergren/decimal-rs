//! Elementary functions over 64 pseudorandom operands per type. Several
//! operands keep the branch predictor from learning a single path. Prints
//! the fastest of nine batches, which suits a shared machine.
#![allow(
    clippy::unwrap_used,
    reason = "Invalid benchmark inputs must fail the run."
)]

use std::{hint::black_box, time::Instant};

use decimal::{Bid32, Bid64, Bid128, Bid256, Context, Decimal, Fixed128};

/// Time one function over all operands.
fn bench<T, U>(name: &str, xs: &[T], mut f: impl FnMut(&T) -> U) {
    let mut n = 1usize;
    let mut best = f64::INFINITY;
    let mut rounds = 0;
    while rounds < 9 {
        let start = Instant::now();
        for _ in 0..n {
            for x in xs {
                black_box(f(black_box(x)));
            }
        }
        let t = start.elapsed().as_secs_f64();
        if t < 2e-3 {
            n *= 2;
            continue;
        }
        best = best.min(t * 1e9 / (n * xs.len()) as f64);
        rounds += 1;
    }
    println!("{name:<22} {best:>14.1} ns/op");
}

/// Decimal digits with an adjusted exponent of -1.
fn operands(count: usize, digits: usize) -> Vec<String> {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    (0..count)
        .map(|_| {
            let tail: String = (1..digits)
                .map(|_| char::from(b'0' + (next() % 10) as u8))
                .collect();
            format!("0.{}{tail}", 1 + next() % 9)
        })
        .collect()
}

fn main() {
    macro_rules! compact {
        ($t:ty, $digits:literal) => {
            let xs: Vec<$t> = operands(64, $digits)
                .iter()
                .map(|s| s.parse().unwrap())
                .collect();
            compact!(@ops $t, xs, try_exp try_ln try_sin try_asin try_atan try_tanh);
            let y = xs[0];
            bench(concat!(stringify!($t), " pow"), &xs, |x| x.try_pow(&y));
        };
        (@ops $t:ty, $xs:ident, $($op:ident)*) => {
            $(bench(concat!(stringify!($t), " ", stringify!($op)), &$xs, |x| x.$op());)*
        };
    }
    compact!(Bid32, 7);
    compact!(Bid64, 16);
    compact!(Bid128, 34);
    compact!(Bid256, 70);
    compact!(Fixed128<18>, 18);
    for p in [16, 50, 100, 1000, 10_000] {
        let xs: Vec<Decimal> = operands(4, p).iter().map(|s| s.parse().unwrap()).collect();
        let mut cx = Context::new(p).unwrap();
        macro_rules! context {
            ($($op:ident)*) => {
                $(bench(&format!("{p} digits {}", stringify!($op)), &xs, |x| cx.$op(x));)*
            };
        }
        context!(exp ln sin atan);
    }
}
