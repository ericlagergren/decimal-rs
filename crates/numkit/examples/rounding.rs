//! Compare rounding rules for a half-cent tie in division and conversion.
use numkit::{ConversionError, DecimalConvert, Fixed64, Rounding, d64, dec};

type Cents = Fixed64<2>;

fn main() -> Result<(), ConversionError> {
    // Half of 1.25 lies exactly between 0.62 and 0.63.
    let amount = dec!(1.25 as Cents);
    let two = dec!(2 as Cents);
    let even = amount.checked_div(two, Rounding::HalfEven)?;
    let up = amount.checked_div(two, Rounding::HalfUp)?;
    assert_eq!(even.raw(), 62);
    assert_eq!(up.raw(), 63);
    println!("Half of {amount} rounds to {even} with ties to even and {up} with ties up.");

    // The same tie occurs when converting an exact decimal float to cents.
    let half = dec!(0.625 as d64);
    assert_eq!(Cents::try_from_exact(&half), Err(ConversionError::Inexact));
    assert_eq!(Cents::try_from_rounded(&half, Rounding::HalfEven)?, even);
    assert_eq!(Cents::try_from_rounded(&half, Rounding::HalfUp)?, up);
    Ok(())
}
