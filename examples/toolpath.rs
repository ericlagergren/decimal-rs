//! Measure a tool move in millimeters using either fixed or floating point.
use std::error::Error;

use decimal::{Bid64, ConversionError, DecimalArithmetic, DecimalRoots, Fixed64};

fn distance<T: DecimalArithmetic + DecimalRoots>(
    [x0, y0, z0]: &[T; 3],
    [x1, y1, z1]: &[T; 3],
) -> Result<T, ConversionError> {
    let dx = x1.try_sub(x0)?;
    let dy = y1.try_sub(y0)?;
    let dz = z1.try_sub(z0)?;
    let length = dx.try_hypot3(&dy, &dz)?;
    // IEEE arithmetic can return infinity or NaN even when the call succeeds.
    if !length.is_finite() {
        return Err(ConversionError::NonFinite);
    }
    Ok(length)
}

fn main() -> Result<(), Box<dyn Error>> {
    // Move one millimeter along each axis.
    type Mm = Fixed64<4>;
    let display = distance(&[Mm::default(); 3], &["1".parse()?; 3])?;
    let planner = distance(&[Bid64::ZERO; 3], &[Bid64::ONE; 3])?;
    println!("Display: {display} mm, planner: {planner} mm");
    assert_eq!(display, "1.7321".parse()?);
    assert_eq!(planner, "1.732050807568877".parse()?);
    Ok(())
}
