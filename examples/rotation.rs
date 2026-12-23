//! Generate 50-place reference values for a 15-degree rotation.
use std::error::Error;

use decimal::{Context, Decimal, Status};

fn main() -> Result<(), Box<dyn Error>> {
    // Work with extra digits while converting the angle to radians.
    let mut ctx = Context::new(65)?;
    ctx.traps = !(Status::INEXACT | Status::ROUNDED);
    let pi = ctx.pi();
    let angle = ctx.div(&pi, &Decimal::from(12));
    let (sin, cos) = ctx.sin_cos(&angle);

    // Rotating (1, 0) gives (cos θ, sin θ). Round only for the output table.
    let x = ctx.quantize(&cos, 50);
    let y = ctx.quantize(&sin, 50);
    ctx.check()?;
    println!("x = {x}\ny = {y}");

    // Independent reference: (sqrt(6) ± sqrt(2)) / 4.
    assert_eq!(
        x.to_string(),
        "0.96592582628906828674974319972889736763390483900840"
    );
    assert_eq!(
        y.to_string(),
        "0.25881904510252076234889883762404832834906890131993"
    );
    Ok(())
}
