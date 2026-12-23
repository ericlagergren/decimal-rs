//! Same-width arithmetic across BID and DPD encodings.
use std::{hint::black_box, time::Instant};

use decimal::{
    Bid32, Bid64, Bid128, DecimalConvert, DecimalOperand, Dpd32, Dpd64, Dpd128, Fixed64, Fixed256,
};

/// Time a batch large enough to amortize the timer.
fn sample<T>(label: &str, f: impl Fn() -> T) {
    let mut n = 128;
    loop {
        let start = Instant::now();
        for _ in 0..n {
            black_box(f());
        }
        let ns = start.elapsed().as_nanos();
        if ns >= 5_000_000 {
            println!("{label},{n},{ns}");
            break;
        }
        n *= 2;
    }
}

/// Check the raw result against explicit transcoding outside the timed loop.
macro_rules! pair {
    ($lhs:ty, $rhs:ty) => {{
        let x = "123.45".parse::<$lhs>()?;
        let y = "2.50".parse::<$rhs>()?;
        let same = <$lhs>::from(y);
        let label = stringify!($lhs);
        sample(&format!("{label},native_add"), || black_box(x) + black_box(same));
        macro_rules! run {
            ($op:tt, $name:literal) => {{
                let f = || black_box(x) $op black_box(y);
                assert_eq!(f().to_bits(), (x $op same).to_bits());
                sample(&format!("{label},{}", $name), f);
            }};
        }
        run!(+, "add");
        run!(-, "sub");
        run!(*, "mul");
        run!(/, "div");
        run!(%, "rem");
    }};
}

/// Exercise the public generic bound with inline and wide coefficients.
fn cents<T: DecimalOperand>(label: &str, x: &T) {
    let convert = || Fixed64::<2>::try_from_exact(black_box(x));
    assert_eq!(convert(), Ok(Fixed64::from_raw(12345)));
    sample(label, convert);
}

fn main() -> Result<(), decimal::ParseError> {
    println!("left,operation,iterations,ns");
    cents("Bid64,operand_to_cents", &"123.45".parse::<Bid64>()?);
    cents(
        "Fixed256,operand_to_cents",
        &Fixed256::<2>::from_raw([12345, 0, 0, 0]),
    );
    pair!(Bid32, Dpd32);
    pair!(Dpd32, Bid32);
    pair!(Bid64, Dpd64);
    pair!(Dpd64, Bid64);
    pair!(Bid128, Dpd128);
    pair!(Dpd128, Bid128);
    Ok(())
}
