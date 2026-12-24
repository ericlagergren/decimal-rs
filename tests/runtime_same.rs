//! A signed overflow can still yield an exact result at a coarser scale.
use decimal::{Compact64, ConversionError, Scaled96, Scaled128, Scaled256};

#[test]
fn exact_after_carry() -> Result<(), ConversionError> {
    macro_rules! check {
        ($t:ty, $m:expr, $s:expr, $delta:expr) => {{
            type T = $t;
            let x = T::parse_exact(&format!("{}e-2", $m))?;
            let y = T::parse_exact(&format!("{}e-2", $delta))?;
            let z = x.checked_add(y)?;
            assert_eq!(z.scale(), 1);
            assert_eq!(z.to_string(), $s);
            let minus = y.checked_neg()?;
            assert_eq!(x.checked_sub(minus)?.raw(), z.raw());
            assert!(x.checked_add(T::parse_exact("0.01")?).is_err());
            assert_eq!(T::MIN.checked_sub(T::MIN)?.scale(), T::MIN_SCALE);
            let a = T::parse_quantum("1.20")?;
            let b = T::parse_quantum("-0.30")?;
            for (c, want) in [(a.checked_add(b)?, "0.90"), (a.checked_sub(b)?, "1.50")] {
                assert_eq!(c.scale(), 2);
                assert_eq!(c.to_string(), want);
            }
        }};
    }
    check!(Compact64, (1i128 << 55) - 1, "360287970189639.7", 3);
    check!(
        Scaled96,
        (1i128 << 95) - 1,
        "396140812571321687967719751.7",
        3
    );
    check!(
        Scaled128,
        i128::MAX,
        "1701411834604692317316873037158841057.3",
        3
    );
    check!(
        Scaled256,
        "57896044618658097711785492504343953926634992332820282019728792003956564819967",
        "578960446186580977117854925043439539266349923328202820197287920039565648199.7",
        3
    );
    const Z: Result<Scaled128, ConversionError> =
        Scaled128::new(1, i32::MAX).checked_sub(Scaled128::new(1, i32::MAX));
    assert_eq!((Z?.raw(), Z?.scale()), (0, i32::MAX));
    Ok(())
}
