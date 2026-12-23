//! Measure one BID32 addition workload per process.
use std::hint::black_box;

use decimal::Bid32;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let case = args.next().ok_or("missing workload")?;
    let iterations = args.next().ok_or("missing count")?.parse::<u64>()?;
    let (x, y) = match case.as_str() {
        "short" => ("123.45", "2.50"),
        "carry" => ("9999999", "1"),
        "steered" => ("8999999", "-8000000"),
        "align" => ("12.345", "0.1259"),
        "gap" => ("1E+60", "1E-60"),
        "tiny" => ("1E-101", "2E-101"),
        _ => return Err("unknown workload".into()),
    };
    let x = x.parse::<Bid32>()?;
    let y = y.parse::<Bid32>()?;
    for _ in 0..iterations {
        let _ = black_box(black_box(x) + black_box(y));
    }
    Ok(())
}
