//! Compare direct roots at the destination quantum with the wide backend.

use decimal::{
    ConversionError, DecimalConvert, DecimalFixed, DecimalRoots, Fixed32, Fixed64, Fixed96,
    Fixed128, Fixed256, Rounding,
};

#[test]
fn compact_roots() -> Result<(), ConversionError> {
    for mode in [
        Rounding::HalfEven,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::Down,
        Rounding::Up,
        Rounding::Ceiling,
        Rounding::Floor,
        Rounding::ZeroFiveUp,
    ] {
        for n in [
            -1,
            0,
            1,
            2,
            25,
            26,
            30,
            31,
            99,
            100,
            101,
            i32::MAX as i128,
            u32::MAX as i128,
            u32::MAX as i128 + 1,
            u64::MAX as i128,
            u64::MAX as i128 + 1,
            i128::MAX / 100,
            i128::MAX,
        ] {
            macro_rules! check {
                ($s:expr) => {{
                    let a = Fixed128::<$s>::from_raw(n);
                    let wide = Fixed256::<$s>::from_i128(n);
                    let want = wide
                        .try_sqrt_round(mode)
                        .and_then(|v| Fixed128::<$s>::try_from_exact(&v));
                    assert_eq!(a.try_sqrt_round(mode), want, "{a} {mode:?}");
                    if mode == Rounding::HalfEven {
                        assert_eq!(a.try_sqrt(), want);
                    }
                }};
            }
            check!(0);
            check!(2);
            check!(38);
        }
    }
    assert_eq!(
        Fixed32::<20>::from_raw(1).try_sqrt(),
        Err(ConversionError::Range)
    );
    assert_eq!(Fixed64::<2>::from_raw(12345).try_sqrt()?.raw(), 1111);
    assert_eq!(Fixed96::<2>::from_raw(12345)?.try_sqrt()?.raw(), 1111);
    Ok(())
}
