//! Check scale-only dispatch against full-width mixed multiplication.
use numkit::{Fixed32, Fixed64, Fixed96, Fixed128, Rounding};

#[test]
fn boundaries() {
    macro_rules! check {
        ($t:ident, $s:expr) => {{
            type T = $t<{ $s }>;
            for mode in [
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
                for x in [T::MIN, T::MAX, T::ZERO, T::MIN.checked_add(T::MAX).unwrap()] {
                    for y in [T::MIN, T::MAX, T::ZERO, T::MIN.checked_add(T::MAX).unwrap()] {
                        assert_eq!(
                            x.checked_mul(y, mode),
                            x.checked_mul_to::<{ $s }, { $s }>(y, mode)
                        );
                    }
                }
            }
        }};
    }
    macro_rules! width {
        ($t:ident, $tiny:literal, $overflow:literal) => {{
            check!($t, 0);
            check!($t, $tiny - 1);
            check!($t, $tiny);
            check!($t, 1 - $overflow);
            check!($t, -$overflow);
            check!($t, i16::MIN);
            check!($t, i16::MAX);
        }};
    }
    width!(Fixed32, 19, 10);
    width!(Fixed64, 39, 19);
    width!(Fixed96, 58, 29);
    width!(Fixed128, 77, 39);
}
