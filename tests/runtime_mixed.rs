//! Native alignment must preserve the preferred quantum or retry exactly.
use decimal::{Compact64, ConversionError, Scaled96, Scaled128};

#[test]
fn mixed_signed_sums() -> Result<(), ConversionError> {
    macro_rules! check {
        ($t:ty) => {{
            type T = $t;
            let x = T::parse_quantum("-1.2")?;
            let y = T::parse_quantum("1.2000")?;
            for z in [x.checked_add(y)?, y.checked_add(x)?] {
                assert_eq!((z.raw(), z.scale()), (0, 4));
            }
            assert_eq!(x.checked_sub(y)?.raw(), -24000);
            assert_eq!(y.checked_sub(x)?.raw(), 24000);
            let z = T::parse_exact(&format!("0e{}", -i64::from(T::MIN_SCALE)))?;
            let tiny = T::parse_exact(&format!("1e-{}", T::MAX_SCALE))?;
            assert_eq!(z.checked_sub(tiny)?.raw(), -1);
            assert_eq!(tiny.checked_add(z)?.scale(), T::MAX_SCALE);
            assert!(T::MAX.checked_add(tiny).is_err());
        }};
    }
    check!(Compact64);
    check!(Scaled96);
    check!(Scaled128);
    Ok(())
}

#[test]
fn expansion_overflows_before_cancellation() -> Result<(), ConversionError> {
    const X: Scaled128 = Scaled128::new(2, 0);
    const Y: Scaled128 = Scaled128::new(i128::MIN, 38);
    const Z: Result<Scaled128, ConversionError> = X.checked_add(Y);
    assert_eq!(
        (Z?.raw(), Z?.scale()),
        (29858816539530768268312696284115894272, 38)
    );
    let x = Scaled128::new(1, 0);
    assert_eq!(
        x.checked_sub(Scaled128::new(1, 38))?.raw(),
        10i128.pow(38) - 1
    );
    assert!(x.checked_sub(Scaled128::new(1, 39)).is_err());
    Ok(())
}
