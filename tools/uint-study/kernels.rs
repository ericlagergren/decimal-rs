//! Measure identical live operands in both directions. Built as a release example.
use std::{hint::black_box as hide, time::Instant};

use ruint::aliases::{U512 as Wide, U1024 as Int};
#[path = "../src/elementary/arith.rs"]
mod arith;
const ONE: Int = Int::from_limbs_slice(&[10]).wrapping_pow(Int::from_limbs_slice(&[128]));

fn time<T>(n: usize, f: &mut impl FnMut() -> T) -> f64 {
    let start = Instant::now();
    for _ in 0..n {
        hide(f());
    }
    start.elapsed().as_secs_f64() * 1e9 / n as f64
}
fn pair<T: Eq + std::fmt::Debug>(
    name: &str,
    n: usize,
    mut f: impl FnMut() -> T,
    mut g: impl FnMut() -> T,
) {
    assert_eq!(f(), g(), "{name}");
    time(n / 4, &mut f);
    time(n / 4, &mut g);
    for i in 0..20 {
        let (a, b) = if i % 2 == 0 {
            (time(n, &mut f), time(n, &mut g))
        } else {
            let b = time(n, &mut g);
            (time(n, &mut f), b)
        };
        println!("{name} {a} {b}");
    }
}
fn main() {
    use arith::{
        by_word, div_rem, extend, lt, narrow, power, product, rescale, tail_quotient, word,
    };
    let w = Wide::MAX.wrapping_sub(Wide::from(21));
    let x = extend(w);
    let mut seed = 0x8f01ddaa57a891e5u64;
    let mut next = |m: usize| {
        let mut a = [0; 16];
        for v in a.iter_mut().take(m) {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            *v = seed;
        }
        Int::from_limbs(a)
    };
    pair(
        "extend",
        400000,
        || extend(hide(w)),
        || Int::from_limbs_slice(hide(w).as_limbs()),
    );
    pair(
        "narrow",
        400000,
        || narrow(hide(x)),
        || Wide::wrapping_from_limbs_slice(hide(x).as_limbs()),
    );
    pair(
        "word",
        400000,
        || word(hide(0x729cc0d5u64)),
        || Int::from_limbs_slice(&[hide(0x729cc0d5u64)]),
    );
    for (m, n) in [
        (1, 1),
        (1, 7),
        (7, 1),
        (4, 4),
        (7, 7),
        (8, 8),
        (11, 5),
        (14, 7),
        (16, 16),
    ] {
        let (a, b) = (next(m), next(n));
        pair(
            &format!("mul_{m}x{n}"),
            30000,
            || product(hide(a), hide(b)),
            || hide(a).wrapping_mul(hide(b)),
        );
        if m >= n {
            pair(
                &format!("lt_{m}x{n}"),
                120000,
                || lt(hide(a), hide(b)),
                || hide(a).overflowing_sub(hide(b)).1,
            );
            pair(
                &format!("div_{m}x{n}"),
                9000,
                || div_rem(hide(a), hide(b)),
                || hide(a).div_rem(hide(b)),
            );
        }
    }
    // Mixed lengths and leading/trailing zero limbs exercise both branch directions.
    let data: Vec<_> = (0..128)
        .map(|i| {
            let a = next(1 + (i * 11 % 14));
            let b = if i % 4 == 0 {
                ONE
            } else {
                next(1 + (i * 13 % 8))
            };
            (a, b)
        })
        .collect();
    for &(x, y) in &data {
        assert_eq!(product(x, y), x.wrapping_mul(y));
        assert_eq!(lt(x, y), x.overflowing_sub(y).1);
    }
    let cycle = || data.iter().cycle().copied();
    let (mut x, mut y) = (cycle(), cycle());
    pair(
        "mul_mixed",
        128 * 512,
        || {
            let (a, b) = x.next().unwrap();
            product(hide(a), hide(b))
        },
        || {
            let (a, b) = y.next().unwrap();
            hide(a).wrapping_mul(hide(b))
        },
    );
    pair(
        "lt_mixed",
        128 * 1024,
        || {
            let (a, b) = x.next().unwrap();
            lt(hide(a), hide(b))
        },
        || {
            let (a, b) = y.next().unwrap();
            hide(a).overflowing_sub(hide(b)).1
        },
    );
    let y = next(14);
    let d = next(7);
    pair(
        "tail",
        9000,
        || tail_quotient(hide(y), hide(d)),
        || hide(y).wrapping_div(hide(d)),
    );
    pair(
        "rescale",
        9000,
        || rescale(hide(y)),
        || hide(y).wrapping_div(ONE),
    );
    pair(
        "by_word",
        30000,
        || by_word(hide(d), hide(37)),
        || hide(d).wrapping_div(word(hide(37))),
    );
    for n in [3, 128, 308] {
        pair(
            &format!("power_{n}"),
            4000,
            || power(hide(word(10)), hide(n)),
            || hide(word(10)).wrapping_pow(word(u64::from(hide(n)))),
        );
    }
    let r = arith::isqrt(y);
    assert!(r * r <= y && (r + Int::ONE) * (r + Int::ONE) > y);
}
