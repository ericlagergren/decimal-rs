//! Exercise the actual public methods. Each line includes the full result for cross-checks.
use std::{hint::black_box, time::Instant};

use decimal::{Bid64, Bid128, Bid256, Dpd128, Numeric, Scaled128};

fn run<T: std::fmt::Debug>(name: &str, count: usize, mut call: impl FnMut() -> T) {
    let value = format!("{:?}", call());
    for _ in 0..3 {
        black_box(call());
    }
    let start = Instant::now();
    for _ in 0..count {
        black_box(call());
    }
    let ns = start.elapsed().as_secs_f64() * 1e9 / count as f64;
    println!("{name} {ns} {value}");
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    macro_rules! sample {
        ($ty:ty,$label:literal,$op:ident,$vals:expr) => {
            for s in $vals {
                let x = s.parse::<$ty>()?;
                run(&format!("{}/{}/{}", $label, stringify!($op), s), if matches!(s,"-18"|"18"|"100000"|"999999.9"|"1e7"|"123456789"|"1234567890123456789012"|"0"|"inf") { 20000 } else { 35 }, || {
                    black_box(x).$op()
                });
            }
        };
    }
    sample!(
        Bid128,
        "bid128",
        try_erfc,
        [
            "0.5",
            "7.999969482421875",
            "8",
            "8.125",
            "9.9999",
            "10",
            "11.9999",
            "12",
            "15.9999",
            "16",
            "23.9999",
            "24",
            "31.9999",
            "32",
            "63.999",
            "64",
            "100",
            "512",
            "99999",
            "100000",
            "999999.9",
            "1e7",
            "123456789",
            "1234567890123456789012",
            "0",
            "inf",
            "-8",
            "-18"
        ]
    );
    sample!(Bid128, "bid128", try_erf, ["8", "-10", "17.99", "18"]);
    sample!(
        Bid256,
        "bid256",
        try_erfc,
        ["8", "10.125", "63.999999", "64", "2048"]
    );
    sample!(Bid64, "bid64", try_erfc, ["8", "16", "64"]);
    sample!(Dpd128, "dpd128", try_erfc, ["8.25", "32"]);
    sample!(Scaled128, "scaled", try_erfc, ["8", "10", "100"]);
    sample!(Numeric<70,48>,"numeric",try_erfc,["8","9"]);
    Ok(())
}
