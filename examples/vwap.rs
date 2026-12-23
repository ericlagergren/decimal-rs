//! Report the volume-weighted average price of a partially filled order.
use decimal::{ConversionError, Rounding, Scaled128};

fn average_price(fills: &[(&str, &str)]) -> Result<Scaled128, ConversionError> {
    let mut shares = Scaled128::default();
    let mut cost = Scaled128::default();
    for &(quantity, price) in fills {
        let quantity: Scaled128 = quantity.parse()?;
        let price = price.parse()?;
        shares = shares.checked_add(quantity)?;
        // Keep fractional cents from each fill until the order is complete.
        cost = cost.checked_add(quantity.checked_mul_exact(price)?)?;
    }
    // Divide straight to the four decimal places used on the trade report.
    cost.checked_div_to(shares, 4, Rounding::HalfEven)
}

fn main() -> Result<(), ConversionError> {
    let fills = [("125", "19.95"), ("50.5", "19.975"), ("25.5", "20.01")];
    let price = average_price(&fills)?;
    println!("Average fill price: {price}");
    assert_eq!(price.scale(), 4);
    assert_eq!(price, "19.9639".parse()?);
    assert_eq!(average_price(&[]), Err(ConversionError::DivisionByZero));
    Ok(())
}
