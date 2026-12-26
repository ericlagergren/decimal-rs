//! Single rounding at a fixed quantum, including cancellation and signed overflow.
use numkit::{
    ConversionError, DecimalArithmetic, DecimalConvert, DecimalFixed, Fixed32, Fixed64, Fixed96,
    Fixed128, Fixed256, Rounding,
};

#[test]
fn fused_rounding() -> Result<(), ConversionError> {
    type T = Fixed128<2>;
    type U = Fixed256<2>;
    for r in [
        Rounding::HalfEven,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
        Rounding::Down,
        Rounding::Up,
        Rounding::Ceiling,
        Rounding::Floor,
        Rounding::ZeroFiveUp,
    ] {
        for a in [
            -151,
            -150,
            -149,
            -50,
            0,
            49,
            50,
            51,
            150,
            550,
            i128::MIN,
            i128::MAX,
        ] {
            for b in [1, -1, 50, -100, 100, 101, 200] {
                for c in [0, 1, -1, 5, -6, i128::MAX, i128::MIN] {
                    let value =
                        T::from_raw(a).try_mul_add_round(&T::from_raw(b), &T::from_raw(c), r);
                    let want = U::from_i128(a)
                        .checked_mul_add(U::from_i128(b), U::from_i128(c), r)
                        .and_then(|v| T::try_from_exact(&v));
                    assert_eq!(value, want, "{a} * {b} + {c} ({r:?})");
                }
            }
        }
    }
    // Rounding the product first would yield 1 instead of 2.
    let x = Fixed64::<2>::from_raw(1);
    assert_eq!(x.try_mul_add(&Fixed64::from_raw(50), &x)?.raw(), 2);
    let y = Fixed96::<2>::from_raw(1)?;
    assert_eq!(y.try_mul_add(&Fixed96::from_raw(50)?, &y)?.raw(), 2);
    let z = Fixed32::<2>::from_raw(i32::MAX);
    assert_eq!(
        z.try_mul_add(&Fixed32::from_raw(100), &z),
        Err(ConversionError::Range)
    );
    Ok(())
}

#[test]
fn full_width_intermediates() {
    type T = Fixed128<38>;
    type U = Fixed256<38>;
    for r in [
        Rounding::HalfEven,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
        Rounding::Up,
        Rounding::Down,
        Rounding::Floor,
        Rounding::Ceiling,
        Rounding::ZeroFiveUp,
    ] {
        for a in [i128::MAX, i128::MIN] {
            for b in [i128::MIN, i128::MAX, 10i128.pow(38), 1, -1] {
                for c in [i128::MIN, i128::MAX, 0] {
                    let value =
                        T::from_raw(a).try_mul_add_round(&T::from_raw(b), &T::from_raw(c), r);
                    let want = U::from_i128(a)
                        .checked_mul_add(U::from_i128(b), U::from_i128(c), r)
                        .and_then(|v| T::try_from_exact(&v));
                    assert_eq!(value, want, "{a} * {b} + {c} ({r:?})");
                }
            }
        }
    }
}
