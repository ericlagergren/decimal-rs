//! Native product acceptance requires a representable scale and coefficient.
use numkit::{Compact64, ConversionError, DotNetDecimal, Rounding, Scaled96, Scaled128};

#[test]
fn preferred_product() -> Result<(), ConversionError> {
    macro_rules! check {
        ($ty:ty) => {{
            type T = $ty;
            let a = T::parse_quantum("-1.20")?;
            let b = T::parse_quantum("2.000")?;
            for z in [
                a.checked_mul_exact(b)?,
                a.checked_mul(b, Rounding::Up)?,
                a.const_mul(b, Rounding::Down)?,
            ] {
                assert_eq!((z.raw(), z.scale()), (-240000, 5));
            }
            let tiny = T::parse_exact(&format!("1e-{}", T::MAX_SCALE))?;
            let half = T::parse_exact("0.5")?;
            assert_eq!(tiny.checked_mul_exact(half), Err(ConversionError::Inexact));
            for r in [
                Rounding::HalfEven,
                Rounding::HalfUp,
                Rounding::Down,
                Rounding::HalfDown,
                Rounding::HalfCeiling,
                Rounding::HalfFloor,
                Rounding::Floor,
                Rounding::Ceiling,
                Rounding::Up,
                Rounding::ZeroFiveUp,
            ] {
                let z = tiny.checked_mul(half, r)?;
                let up = matches!(
                    r,
                    Rounding::HalfUp
                        | Rounding::HalfCeiling
                        | Rounding::Ceiling
                        | Rounding::Up
                        | Rounding::ZeroFiveUp
                );
                assert_eq!((z.raw(), z.scale()), (i128::from(up), T::MAX_SCALE));
            }
            let zero = T::parse_exact(&format!("0e-{}", T::MAX_SCALE))?;
            assert_eq!(zero.checked_mul_exact(half)?.scale(), T::MAX_SCALE);
            assert_eq!(
                T::MIN.checked_mul_exact(T::parse_exact("-1")?),
                Err(ConversionError::Range)
            );
            let ten = T::parse_exact("10")?;
            let max = T::parse_exact(&T::MAX.raw().to_string())?;
            let z = max.checked_mul_exact(ten)?;
            assert_eq!((z.raw(), z.scale()), (max.raw(), -1));
        }};
    }
    check!(Compact64);
    check!(Scaled96);
    check!(Scaled128);
    const Z: Result<Scaled128, ConversionError> =
        Scaled128::new(i128::MIN, 2).const_mul(Scaled128::new(1, 3), Rounding::HalfEven);
    assert_eq!((Z?.raw(), Z?.scale()), (i128::MIN, 5));
    let z = DotNetDecimal::new(true, 0, 3)?
        .const_mul(DotNetDecimal::new(false, 1, 4)?, Rounding::Floor)?;
    assert_eq!(z.to_bits(), DotNetDecimal::new(true, 0, 7)?.to_bits());
    Ok(())
}
