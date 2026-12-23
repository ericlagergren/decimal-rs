//! Public methods on fixed and interchange encodings, including slow paths.
use std::{hint::black_box as hide, time::Instant};

use decimal::{Bid128, Bid256, Fixed128, Numeric};
fn run<T: std::fmt::Debug>(name: &str, n: usize, mut f: impl FnMut() -> T) {
    let answer = format!("{:?}", f());
    for _ in 0..n / 10 {
        hide(f());
    }
    let start = Instant::now();
    for _ in 0..n {
        hide(f());
    }
    let ns = start.elapsed().as_secs_f64() * 1e9 / n as f64;
    println!("{name} {ns} {answer}");
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    macro_rules! measure {
        ($t:ty,$label:literal) => {{
            let x = "1.987654321".parse::<$t>()?;
            let y = "0.718281828".parse::<$t>()?;
            run(concat!($label, "/pow"), 30, || hide(x).try_pow(hide(&y)));
            run(concat!($label, "/ln"), 80, || hide(x).try_ln());
            run(concat!($label, "/sin"), 100, || hide(y).try_sin());
            run(concat!($label, "/asin"), 65, || hide(y).try_asin());
            run(concat!($label, "/exp"), 85, || hide(x).try_exp());
        }};
    }
    measure!(Bid128, "bid128");
    measure!(Bid256, "bid256");
    measure!(Fixed128<12>, "fixed");
    measure!(Numeric<50,12>, "numeric");
    for (s, n) in [
        ("1.987654321", 2),
        ("2", 200),
        ("3", 201),
        ("9", 99),
        ("123456789", 17),
        ("1.12345678901234567890123456789", 5),
        ("1.12345678901234567890123456789", -4),
        ("1.1234567890123456789012345678901234567890123456789", 1),
        ("1234567890123456789012345678901234", 4),
        ("1.000000000000000000000000000000001", 512),
        ("1.1234567890123456789012345678901234567890123456789", 3),
    ] {
        let x = s.parse::<Bid256>()?;
        run(
            &format!("bid256/powi_{n}"),
            if n == 512 { 120 } else { 2000 },
            || hide(x).try_powi(hide(n)),
        );
    }
    for (s, n) in [
        ("0.5", -20),
        ("10", 152),
        ("10", 153),
        ("2", 508),
        ("2", 509),
        ("18446744073709551616", 7),
        ("9999999999999999999999999999999999999999999999999999999999999999999999", 2),
        ("99999999999999999999999999999999999999", 4),
        ("12345678901234567890", 3),
        ("1.0000000000000000000000001", 12),
        ("2.01", 9),
    ] {
        let x = s.parse::<Bid256>()?;
        run(&format!("extra/{s}_{n}"), 1000, || hide(x).try_powi(hide(n)));
    }
    for s in ["7.999969482421875", "8"] {
        let x = s.parse::<Bid128>()?;
        run(&format!("bid128/erfc_{s}"), 15, || hide(x).try_erfc());
    }
    let x = "-1.5".parse::<Bid128>()?;
    run("bid128/gamma", 10, || hide(x).try_gamma());
    Ok(())
}
