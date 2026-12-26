//! Rust side of the matched decimal arithmetic benchmark.
//!
//! The Python driver supplies a library, operation, two decimal strings and
//! a precision. Parse once, time repeated arithmetic and print the iteration
//! count, elapsed nanoseconds and value for independent checking.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    reason = "Malformed benchmark jobs are fatal."
)]

use std::{env, hint::black_box, time::Instant};

use numkit::{Context, Decimal, DotNetDecimal, Fixed64, Rounding};

fn measure<T: std::fmt::Display>(mut operation: impl FnMut() -> T) {
    let value = operation().to_string();
    let mut count = 32u64;
    loop {
        let start = Instant::now();
        for _ in 0..count {
            black_box(operation());
        }
        let ns = start.elapsed().as_nanos();
        if ns >= 10_000_000 {
            println!("{count} {ns} {value}");
            return;
        }
        count *= 2;
    }
}

fn main() {
    let args: Vec<_> = env::args().collect();
    let [_, lib, op, x, y, p] = args.as_slice() else {
        panic!("arguments")
    };
    let mut c = Context::new(p.parse().unwrap()).unwrap();
    macro_rules! run {
        ($ty:ty,$a:ident,$b:ident,$add:expr,$mul:expr,$div:expr) => {{
            let a = x.parse::<$ty>().unwrap();
            let b = y.parse::<$ty>().unwrap();
            match op.as_str() {
                "add" => measure(|| {
                    let ($a, $b) = (black_box(&a), black_box(&b));
                    $add
                }),
                "mul" => measure(|| {
                    let ($a, $b) = (black_box(&a), black_box(&b));
                    $mul
                }),
                "div" => measure(|| {
                    let ($a, $b) = (black_box(&a), black_box(&b));
                    $div
                }),
                _ => unreachable!(),
            }
        }};
    }
    match lib.as_str() {
        "numkit" => run!(Decimal, a, b, c.add(a, b), c.mul(a, b), c.div(a, b)),
        "bigdecimal" => run!(bigdecimal::BigDecimal, a, b, a + b, a * b, a / b),
        "rust_decimal" => run!(
            rust_decimal::Decimal,
            a,
            b,
            a.checked_add(*b).unwrap(),
            a.checked_mul(*b).unwrap(),
            a.checked_div(*b).unwrap()
        ),
        "net" => run!(
            DotNetDecimal,
            a,
            b,
            a.checked_add(*b).unwrap(),
            a.checked_mul(*b).unwrap(),
            a.checked_div(*b).unwrap()
        ),
        "fixed64" => run!(
            Fixed64<5>,
            a,
            b,
            a.checked_add(*b).unwrap(),
            a.checked_mul(*b, Rounding::HalfEven).unwrap(),
            a.checked_div(*b, Rounding::HalfEven).unwrap()
        ),
        _ => unreachable!(),
    }
}
