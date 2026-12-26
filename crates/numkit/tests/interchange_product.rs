//! Compare the non-fused fast path with the exact product plus a
//! same-quantum zero through fused multiply-add.

use numkit::{Bid32, Bid64, Bid128, Dpd32, Dpd64, Dpd128, Rounding, Status};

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
                            Rounding::HalfCeiling,
                            Rounding::HalfFloor,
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

/// Exact results retain their sign and quantum even when a coefficient
/// is zero. Crossing either exponent boundary still needs full rounding.
#[test]
fn exact_product_words() {
    macro_rules! check {
        ($t:ty) => {{
            let parse = |s: &str| s.parse::<$t>().unwrap();
            let hi = <$t>::EMAX + 1 - <$t>::DIGITS as i64;
            let lo = <$t>::EMIN + 1 - <$t>::DIGITS as i64;
            for (x, y, expected, flags) in [
                (
                    parse("-9.97"),
                    parse("8.93"),
                    parse("-89.0321"),
                    Status::EMPTY,
                ),
                (parse("-0.00"), parse("1.0"), parse("-0.000"), Status::EMPTY),
                (parse("-0.0"), parse("-2.0"), parse("0.00"), Status::EMPTY),
                (
                    parse(&format!("3e{hi}")),
                    parse("2"),
                    parse(&format!("6e{hi}")),
                    Status::EMPTY,
                ),
                (
                    parse(&format!("1e{hi}")),
                    parse("1e1"),
                    parse(&format!("10e{hi}")),
                    Status::CLAMPED,
                ),
                (
                    parse(&format!("1e{lo}")),
                    parse("-3"),
                    parse(&format!("-3e{lo}")),
                    Status::SUBNORMAL,
                ),
            ] {
                for mode in [
                    Rounding::HalfEven,
                    Rounding::Down,
                    Rounding::Up,
                    Rounding::ZeroFiveUp,
                ] {
                    let (z, f) = x.mul_round(y, mode);
                    assert_eq!(
                        (z.to_bits(), f),
                        (expected.to_bits(), flags),
                        "{x} * {y} {mode:?}"
                    );
                }
            }
        }};
    }
    check!(Bid32);
    check!(Dpd32);
    check!(Bid64);
    check!(Dpd64);
    check!(Bid128);
    check!(Dpd128);
}

/// Check both operand orders around the u64 limb boundary and around
/// 10^17 squared, where two u64 factors first need decimal128 rounding
/// when both are equal.
#[test]
fn limb_boundary_products() {
    macro_rules! check {
        ($t:ty) => {{
            let limb = 1u128 << 64;
            let root = 10u128.pow(17);
            for a in [root - 1, root, root + 1, limb - 1, limb, limb + 1] {
                let x = a.to_string().parse::<$t>().unwrap();
                for b in [
                    0,
                    1,
                    root - 1,
                    root,
                    root + 1,
                    limb - 1,
                    limb,
                    limb + 1,
                    <$t>::MAX_COEFFICIENT,
                ] {
                    let y = b.to_string().parse::<$t>().unwrap();
                    for (x, y) in [(x, y), (y, x)] {
                        for mode in [Rounding::HalfEven, Rounding::Floor, Rounding::Ceiling] {
                            let (z, f) = x.mul_round(y, mode);
                            let (want, flags) = x.mul_add_round(y, <$t>::ZERO, mode);
                            assert_eq!(
                                (z.to_bits(), f),
                                (want.to_bits(), flags),
                                "{x} * {y} {mode:?}"
                            );
                        }
                    }
                }
            }
        }};
    }
    check!(Bid128);
    check!(Dpd128);
}

/// Exercise all one-to-five digit cuts of a compact decimal128 product,
/// then step over the u128 limit with just one operand larger than u64.
/// A product at the top quantum must also take the exact range fallback.
#[test]
fn compact_and_overflowing_products() {
    macro_rules! check {
        ($t:ty) => {{
            let a = <$t>::MAX_COEFFICIENT;
            let last = u128::MAX / a;
            let etop = <$t>::EMAX + 1 - <$t>::DIGITS as i64;
            for e in [0, etop] {
                let x = format!("{a}e{e}").parse::<$t>().unwrap();
                let zero = format!("0e{e}").parse::<$t>().unwrap();
                for b in [
                    2,
                    10,
                    11,
                    15,
                    100,
                    101,
                    1000,
                    1001,
                    10000,
                    10001,
                    last,
                    last + 1,
                ] {
                    let y = b.to_string().parse::<$t>().unwrap();
                    for (x, y) in [(x, y), (-x, y), (y, x), (y, -x)] {
                        for mode in [
                            Rounding::HalfEven,
                            Rounding::HalfUp,
                            Rounding::HalfDown,
                            Rounding::HalfCeiling,
                            Rounding::HalfFloor,
                            Rounding::Floor,
                            Rounding::Ceiling,
                            Rounding::Down,
                            Rounding::Up,
                            Rounding::ZeroFiveUp,
                        ] {
                            let (z, flags) = x.mul_round(y, mode);
                            let (want, expected) = x.mul_add_round(y, zero, mode);
                            assert_eq!(
                                (z.to_bits(), flags),
                                (want.to_bits(), expected),
                                "{x} * {y} {mode:?}"
                            );
                        }
                    }
                }
            }
        }};
    }
    check!(Bid128);
    check!(Dpd128);
}
