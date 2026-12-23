//! Charge tax once on the subtotal, using fixed cents for storage.
use decimal::{Context, Decimal, Fixed64, Rounding};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    type Cents = Fixed64<2>;
    let price = "19.95".parse::<Cents>()?;
    let subtotal = price.checked_add(price)?;
    let rate = "0.0825".parse::<Decimal>()?;
    let mut ctx = Context::DECIMAL128;
    let tax = ctx.mul(&Decimal::from(subtotal), &rate);
    ctx.check()?;
    let tax = Cents::round_from(&tax, Rounding::HalfEven)?;
    let total = subtotal.checked_add(tax)?;
    println!("{subtotal} + {tax} = {total}");
    assert_eq!(total.raw(), 4319);
    Ok(())
}
