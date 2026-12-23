//! Apply a sensor's gain and offset without losing a small residual.
use decimal::{Bid32, Dpd32, ParseError, Rounding, Status};

fn main() -> Result<(), ParseError> {
    // The sensor sends big-endian DPD. The receiver uses BID arithmetic.
    let packet = "100.01".parse::<Dpd32>()?.to_be_bytes();
    let sample = Dpd32::from_be_bytes(packet);
    let gain: Bid32 = "0.9999".parse()?;
    let offset: Bid32 = "-100".parse()?;

    // decimal32 has seven significant digits. Rounding 99.999999
    // before subtracting the baseline would erase the entire signal.
    let (product, flags) = gain.mul_round(sample, Rounding::HalfEven);
    assert!(flags.contains(Status::INEXACT));
    assert_eq!(product + offset, Bid32::ZERO);

    let (signal, flags) = gain.mul_add_round(sample, offset, Rounding::HalfEven);
    println!("Separate operations: {}, fused: {signal}", product + offset);
    assert!(flags.is_empty());
    assert_eq!(signal, "-0.000001".parse()?);
    Ok(())
}
