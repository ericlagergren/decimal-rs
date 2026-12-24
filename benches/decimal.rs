//! Dependency-free microbenchmarks. Values are parsed outside timed loops.
#![allow(
    clippy::unwrap_used,
    reason = "Invalid benchmark inputs must fail the run."
)]

use std::{hint::black_box, time::Instant};

use decimal::{
    Bid64, Bid128, Context, Decimal, DecimalBuffer, DotNetDecimal, Fixed64, Fixed96, Fixed128,
    Rounding,
};

fn bench<T>(name: &str, mut f: impl FnMut() -> T) {
    let mut n = 1usize;
    loop {
        let start = Instant::now();
        for _ in 0..n {
            black_box(f());
        }
        if start.elapsed().as_millis() >= 10 {
            break;
        }
        n *= 2;
    }
    let mut ns = [0f64; 9];
    for value in &mut ns {
        let start = Instant::now();
        for _ in 0..n {
            black_box(f());
        }
        *value = start.elapsed().as_secs_f64() * 1e9 / n as f64;
    }
    ns.sort_by(f64::total_cmp);
    println!("{name:<26} {:>10.2} ns/op   (median of 9 × {n})", ns[4]);
}

/// Coefficients around the limits of one word, two words and the inline form.
fn widths() {
    for n in [14, 19, 34, 39, 1000] {
        let text = "9081726354".chars().cycle().take(n).collect::<String>();
        let x = text.parse::<Decimal>().unwrap();
        bench(&format!("parse {n} digits"), || {
            black_box(&text).parse::<Decimal>().unwrap()
        });
        bench(&format!("display {n} digits"), || black_box(&x).to_string());
    }
    let mut c = Context::new(34).unwrap();
    let a = "7".repeat(34).parse::<Decimal>().unwrap();
    bench("34 × 34 digits mul", || {
        c.mul(black_box(&a), black_box(&a))
    });
    for zeros in [0, 3, 30] {
        let x = Decimal::from(7 * 10u128.pow(zeros));
        bench(&format!("reduce {zeros} zeros"), || c.reduce(black_box(&x)));
    }
}

/// Functions at the precision of a word kernel and of the general one.
fn functions() {
    for p in [16, 34, 100] {
        let mut c = Context::new(p).unwrap();
        let x = "1.2345678901234567".parse::<Decimal>().unwrap();
        let tail = Decimal::from(40);
        bench(&format!("sin p{p}"), || c.sin(black_box(&x)));
        bench(&format!("sin_cos p{p}"), || c.sin_cos(black_box(&x)));
        bench(&format!("gamma p{p}"), || c.gamma(black_box(&x)));
        bench(&format!("erfc(40) p{p}"), || c.erfc(black_box(&tail)));
    }
}

/// Binary messages of a small and of a full-width value.
fn postgres() {
    use decimal::PostgresNumeric;

    macro_rules! numeric {
        ($t:ty, $raw:expr) => {
            let x = <$t>::from_raw($raw);
            let mut out = [0; 48];
            bench(concat!(stringify!($t), " to pg"), || {
                black_box(x).write_pg_numeric(&mut out).unwrap().len()
            });
            let message = x.write_pg_numeric(&mut out).unwrap();
            bench(concat!(stringify!($t), " from pg"), || {
                <$t>::from_pg_numeric(black_box(message)).unwrap()
            });
        };
    }
    numeric!(Fixed64<2>, 123_456_789);
    numeric!(Fixed128<18>, i128::MAX / 7);
}

fn main() {
    let mut wide = Context::new(10_000).unwrap();
    let a = Decimal::from(10101);
    let b = Decimal::from(11);
    let digits = "10".repeat(512);
    let large = digits.parse::<Decimal>().unwrap();
    bench("wide precision XOR", || {
        wide.xor(black_box(&a), black_box(&b))
    });
    bench("large XOR", || wide.xor(black_box(&large), black_box(&b)));
    bench("1024 digit parse", || {
        black_box(&digits).parse::<Decimal>().unwrap()
    });
    let x = Decimal::new(12345, 2);
    let y = Decimal::new(6789, 2);
    let mut c = Context::default();
    bench("Decimal add", || c.add(black_box(&x), black_box(&y)));
    bench("Decimal mul", || c.mul(black_box(&x), black_box(&y)));
    bench("Decimal div", || c.div(black_box(&x), black_box(&y)));
    // Both coefficients fill the precision. Vary signs and scales so
    // the sums exercise alignment, cancellation and rounding.
    let mut seed = 72947u64;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        seed
    };
    let mut operand = |digits, gap: Option<u64>| {
        let mut s = String::from(if next() % 2 == 0 { "" } else { "-" });
        s.push(char::from(b'1' + (next() % 9) as u8));
        for _ in 1..digits {
            s.push(char::from(b'0' + (next() % 10) as u8));
        }
        format!("{s}E-{}", gap.unwrap_or_else(|| next() % 7))
            .parse::<Decimal>()
            .unwrap()
    };
    let addition = |name: &str, p, pairs: Vec<(Decimal, Decimal)>| {
        let mut ctx = Context::new(p).unwrap();
        let mut inputs = pairs.iter().cycle();
        bench(name, || {
            let (a, b) = inputs.next().unwrap();
            ctx.add(black_box(a), black_box(b))
        });
        let mut out = DecimalBuffer::default();
        let mut inputs = pairs.iter().cycle();
        bench(&format!("{name} into"), || {
            let (a, b) = inputs.next().unwrap();
            black_box(ctx.add_into(&mut out, black_box(a), black_box(b)));
        });
    };
    for p in [16, 34, 100, 1000, 4096] {
        let pairs = (0..256)
            .map(|_| (operand(p, None), operand(p, None)))
            .collect();
        addition(&format!("{p} digits mixed add"), p, pairs);
    }
    // A five-place shift crosses the inline boundary. Keep the whole
    // sum in one case and round a wider second operand in the other.
    for (name, digits, p) in [
        ("34 digits exact add", 34, 40),
        ("34 digits unaligned add", 39, 34),
    ] {
        let pairs = (0..256)
            .map(|_| (operand(34, Some(0)), operand(digits, Some(5))))
            .collect();
        addition(name, p, pairs);
    }
    // A changing accumulator keeps its width throughout each run.
    let mut accumulator = large.clone();
    bench("1024 digit += 1", || {
        accumulator += black_box(&Decimal::ONE);
        black_box(&accumulator);
    });
    let numerator = "9876543210".repeat(102).parse::<Decimal>().unwrap();
    let divisor = "1234567890".repeat(51).parse::<Decimal>().unwrap();
    let mut large_ctx = Context::new(1200).unwrap();
    bench("large display", || black_box(&numerator).to_string());
    bench("large digits", || black_box(&numerator).digits());
    bench("large div_rem", || {
        large_ctx.div_rem(black_box(&numerator), black_box(&divisor))
    });
    bench("large rem_near", || {
        large_ctx.rem_near(black_box(&numerator), black_box(&divisor))
    });
    let one = Decimal::from(1);
    let large = Decimal::from(decimal::BigUint::from(2u8).pow(512));
    for (name, divisor) in [
        ("small", Decimal::from(8)),
        ("repeating", Decimal::from(3)),
        ("2^512", large.clone()),
        ("3 * 2^512", &large * &Decimal::from(3)),
    ] {
        let mut exact = Context::UNLIMITED;
        bench(&format!("exact div {name}"), || {
            black_box(&one).checked_div_exact(black_box(&divisor))
        });
        bench(&format!("unlimited div {name}"), || {
            exact.div(black_box(&one), black_box(&divisor))
        });
    }
    bench("Decimal parse", || {
        black_box("-123456789.12500").parse::<Decimal>().unwrap()
    });
    bench("Decimal display", || black_box(&x).to_string());
    for p in [34, 128, 1024] {
        let mut ctx = Context::new(p).unwrap();
        let a = "7".repeat(p).parse::<Decimal>().unwrap();
        let b = "1234567890123456".parse::<Decimal>().unwrap();
        bench(&format!("{p} digits mul"), || {
            ctx.mul(black_box(&a), black_box(&b))
        });
        bench(&format!("{p} digits div"), || {
            ctx.div(black_box(&a), black_box(&b))
        });
    }

    macro_rules! ieee {
        ($t:ty) => {
            let a = "12345678901234.56".parse::<$t>().unwrap();
            let b = "65432109876543.21".parse::<$t>().unwrap();
            bench(concat!(stringify!($t), " add"), || {
                black_box(a) + black_box(b)
            });
            bench(concat!(stringify!($t), " div"), || {
                black_box(a) / black_box(b)
            });
        };
    }
    ieee!(Bid64);
    ieee!(Bid128);
    macro_rules! fixed {
        ($t:ty) => {
            let a = "123.45".parse::<$t>().unwrap();
            let b = "67.89".parse::<$t>().unwrap();
            bench(concat!(stringify!($t), " add"), || {
                black_box(a).checked_add(black_box(b)).unwrap()
            });
            bench(concat!(stringify!($t), " mul"), || {
                black_box(a)
                    .checked_mul(black_box(b), Rounding::HalfEven)
                    .unwrap()
            });
            bench(concat!(stringify!($t), " div"), || {
                black_box(a)
                    .checked_div(black_box(b), Rounding::HalfEven)
                    .unwrap()
            });
        };
    }
    fixed!(Fixed64<2>);
    fixed!(Fixed96<2>);
    fixed!(Fixed128<2>);
    let a = "123.45".parse::<DotNetDecimal>().unwrap();
    let b = "67.89".parse().unwrap();
    bench("DotNetDecimal add", || {
        black_box(a).checked_add(black_box(b)).unwrap()
    });
    bench("DotNetDecimal div", || {
        black_box(a).checked_div(black_box(b)).unwrap()
    });
    bench("DotNetDecimal div large", || {
        black_box(DotNetDecimal::new(false, DotNetDecimal::MAX_COEFFICIENT, 0).unwrap())
            .checked_div(black_box(b))
            .unwrap()
    });
    let half = "0.5".parse().unwrap();
    bench("DotNetDecimal mul", || {
        black_box(a).checked_mul(black_box(b)).unwrap()
    });
    bench("DotNetDecimal mul exact", || {
        black_box(a).checked_mul_exact(black_box(half)).unwrap()
    });
    let third = format!("7.{}", "3".repeat(60)).parse::<Decimal>().unwrap();
    bench("DotNetDecimal round_from", || {
        DotNetDecimal::round_from(black_box(&third), Rounding::HalfEven).unwrap()
    });
    let a = "1234567890.123456789".parse::<Fixed96<9>>().unwrap();
    bench("Fixed96<9> mul wide", || {
        black_box(a)
            .checked_mul(black_box(a), Rounding::HalfEven)
            .unwrap()
    });
    widths();
    functions();
    postgres();
}
