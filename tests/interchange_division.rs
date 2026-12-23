//! Check preferred exponents, remainder rounding and range fallbacks
//! for the two encodings of decimal128.

use decimal::{Bid128, Dpd128, Rounding, Status};

#[test]
fn division_words_and_flags() {
    macro_rules! check {
        ($t:ty) => {{
            let inexact = Status::ROUNDED | Status::INEXACT;
            let tiny = inexact | Status::UNDERFLOW | Status::SUBNORMAL;
            let max = "9999999999999999999999999999999999";
            for (a, b, mode, result, flags) in [
                ("1.00", "2", Rounding::HalfEven, "0.50", Status::EMPTY),
                ("100", "2", Rounding::Up, "50", Status::EMPTY),
                ("1", "2.00", Rounding::Floor, "0.5", Status::EMPTY),
                (max, max, Rounding::HalfEven, "1", Status::EMPTY),
                (max, "1", Rounding::HalfEven, max, Status::EMPTY),
                (
                    "1",
                    "3",
                    Rounding::HalfEven,
                    "0.3333333333333333333333333333333333",
                    inexact,
                ),
                (
                    "-1",
                    "3",
                    Rounding::Floor,
                    "-0.3333333333333333333333333333333334",
                    inexact,
                ),
                // Here the dividend needs the maximum shift of 67 places.
                (
                    "1",
                    max,
                    Rounding::HalfEven,
                    "1.000000000000000000000000000000000e-34",
                    inexact,
                ),
                (
                    "1",
                    max,
                    Rounding::Ceiling,
                    "1.000000000000000000000000000000001e-34",
                    inexact,
                ),
                (
                    "1e-6176",
                    "2",
                    Rounding::HalfEven,
                    "0e-6176",
                    tiny | Status::CLAMPED,
                ),
                ("-1e-6176", "2", Rounding::HalfUp, "-1e-6176", tiny),
                ("1e-6176", "3", Rounding::Up, "1e-6176", tiny),
                (
                    "1e6144",
                    "0.01",
                    Rounding::HalfEven,
                    "Infinity",
                    inexact | Status::OVERFLOW,
                ),
            ] {
                let (x, y) = (a.parse::<$t>().unwrap(), b.parse::<$t>().unwrap());
                let (z, f) = x.div_round(y, mode);
                assert_eq!(
                    (z.to_bits(), f),
                    (result.parse::<$t>().unwrap().to_bits(), flags),
                    "{a} / {b} {mode:?}"
                );
            }
        }};
    }
    check!(Bid128);
    check!(Dpd128);
}
