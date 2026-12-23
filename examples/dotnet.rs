//! Import a .NET ledger entry without silently rounding a fractional cent.
use decimal::{ConversionError, DecimalConvert, DotNetDecimal, Fixed64};

type Cents = Fixed64<2>;

fn import(words: [u32; 4]) -> Result<Cents, ConversionError> {
    let amount = DotNetDecimal::from_bits(words)?;
    Cents::try_from_exact(&amount)
}

fn main() -> Result<(), ConversionError> {
    // Decimal.GetBits supplies low, middle, high and flags words.
    // The sign bit and scale 3 make this -12.340, exactly -1234 cents.
    let refund = import([12340, 0, 0, 0x8003_0000])?;
    println!("Refund: {refund}");
    assert_eq!(refund.raw(), -1234);

    // A nonzero third place needs a business decision. A reserved flag
    // bit means the input itself is malformed.
    assert_eq!(
        import([12345, 0, 0, 0x8003_0000]),
        Err(ConversionError::Inexact)
    );
    assert_eq!(
        import([12340, 0, 0, 0x8003_0001]),
        Err(ConversionError::Invalid)
    );
    Ok(())
}
