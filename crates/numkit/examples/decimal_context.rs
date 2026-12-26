//! Compare exact division, rounded division and traps at a fixed precision.
use numkit::{Context, Decimal, Rounding, Status};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Trailing zeros change the exponent while preserving the value.
    let one: Decimal = "1.00".parse()?;
    assert_eq!(one, Decimal::ONE);
    assert!(!one.same_quantum(&Decimal::ONE));

    let eight = Decimal::from(8);
    let exact = one.checked_div_exact(&eight)?;
    let mut cx = Context::new(2)?.with_rounding(Rounding::HalfEven);
    let rounded = cx.div(&one, &eight);
    assert_eq!(exact, Decimal::new(125, 3));
    assert_eq!(rounded.to_string(), "0.12");
    assert!(cx.clear_status().contains(Status::INEXACT));
    println!("One eighth is {exact}, or {rounded} to two significant digits.");

    // Each eval reports its own traps. The context retains both calls' flags.
    let mut cx = cx.with_traps(Status::INEXACT);
    assert_eq!(cx.eval(|d| d(&one) / 8), Err(Status::INEXACT));
    let half = cx.eval(|d| d(&one) / 2)?;
    assert_eq!(half, Decimal::new(5, 1));
    assert!(cx.status().contains(Status::INEXACT));
    println!("The inexact trap rejects one eighth and accepts one half ({half}).");
    Ok(())
}
