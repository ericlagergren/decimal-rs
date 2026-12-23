//! Compare the non-fused fast path with the exact product plus a
//! same-quantum zero, which takes the general fused rounding path.

use decimal::{Bid32, Bid64, Bid128, Dpd32, Dpd64, Dpd128, Rounding, Status};

#[test]
fn product_rounding_and_flags() {
    macro_rules! check {
        ($t:ty) => {{
            let max = <$t>::MAX_COEFFICIENT as u128;
            let leading = (max + 1) / 10;
            for a in [1, 2, 5, leading, leading + 1, max - 1, max] {
                for b in [
                    5,
                    10,
                    15,
                    25,
                    leading - 1,
                    leading,
                    leading + 1,
                    max / 2,
                    max,
                ] {
                    let x = a.to_string().parse::<$t>().unwrap();
                    let y = b.to_string().parse::<$t>().unwrap();
                    for x in [x, -x] {
                        for mode in [
                            Rounding::HalfEven,
                            Rounding::HalfUp,
                            Rounding::HalfDown,
                            Rounding::Floor,
                            Rounding::Ceiling,
                            Rounding::Down,
                            Rounding::Up,
                            Rounding::ZeroFiveUp,
                        ] {
                            let (z, f) = x.mul_round(y, mode);
                            let (expected, flags) = x.mul_add_round(y, <$t>::ZERO, mode);
                            assert_eq!(
                                (z.to_bits(), f),
                                (expected.to_bits(), flags),
                                "{x} * {y} {mode:?}"
                            );
                        }
                    }
                }
            }
            // Exercise both sides of the fast path's exponent bounds.
            let etiny = <$t>::EMIN + 1 - <$t>::DIGITS as i64;
            let etop = <$t>::EMAX + 1 - <$t>::DIGITS as i64;
            for e in [etiny, etop - 1, etop] {
                let x = format!("{max}e{e}").parse::<$t>().unwrap();
                let zero = format!("0e{e}").parse::<$t>().unwrap();
                for b in ["0.5", "0.11", "1.5", "9", "11"] {
                    let y = b.parse::<$t>().unwrap();
                    for mode in [Rounding::HalfEven, Rounding::Up, Rounding::Down] {
                        let (z, flags) = x.mul_round(y, mode);
                        let (expected, f) = x.mul_add_round(y, zero, mode);
                        assert_eq!(
                            (z.to_bits(), flags),
                            (expected.to_bits(), f),
                            "{x} * {y} {mode:?}"
                        );
                    }
                }
            }
            let c = format!("-{}e{}", max - 1, <$t>::DIGITS)
                .parse::<$t>()
                .unwrap();
            let max = max.to_string().parse::<$t>().unwrap();
            let ten = "10".parse::<$t>().unwrap();
            assert_eq!(max.mul_round(ten, Rounding::HalfEven).1, Status::ROUNDED);
            // A product rounded before cancellation would lose the final one.
            let (z, flags) = max.mul_add_round(max, c, Rounding::HalfEven);
            assert_eq!(z.to_bits(), <$t>::ONE.to_bits());
            assert_eq!(flags, Status::EMPTY);
        }};
    }
    check!(Bid32);
    check!(Dpd32);
    check!(Bid64);
    check!(Dpd64);
    check!(Bid128);
    check!(Dpd128);
}
