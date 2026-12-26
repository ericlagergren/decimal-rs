//! Multiplying by one with exponent zero preserves the exact input and
//! gives an independent comparison via the general fused rounding path.

use numkit::{Bid32, Bid64, Bid128, Dpd32, Dpd64, Dpd128, Rounding, Status};

#[test]
fn aligned_sums_and_differences() {
    macro_rules! check {
        ($t:ty) => {{
            let last = <$t>::MAX_COEFFICIENT.to_string().parse::<$t>().unwrap();
            let one = <$t>::ONE;
            let tiny = <$t>::MIN_POSITIVE_SUBNORMAL;
            let largest = format!(
                "{}e{}",
                <$t>::MAX_COEFFICIENT,
                <$t>::EMAX + 1 - <$t>::DIGITS as i64
            )
            .parse::<$t>()
            .unwrap();
            let parse = |s: &str| s.parse::<$t>().unwrap();
            let mut cases = vec![
                (last, one),
                (last, last),
                (last, parse("6")),
                (last, parse("16")),
                (last, parse("0.5")),
                (last, parse("0.51")),
                (largest, largest),
                (last, tiny),
                (tiny, tiny),
                (parse("10.00"), parse("10")),
            ];
            for gap in [1, 2, 5, 17, 18, 19, 34, 35, 38, 39] {
                let small = parse(&format!("5e-{gap}"));
                cases.push((last, small));
                cases.push((one, small));
                cases.push((small, last));
            }
            for (a, b) in cases {
                for a in [a, -a] {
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
                        for (c, (z, flags)) in
                            [(b, a.add_round(b, mode)), (-b, a.sub_round(b, mode))]
                        {
                            let (expected, f) = a.mul_add_round(one, c, mode);
                            assert_eq!(
                                (z.to_bits(), flags),
                                (expected.to_bits(), f),
                                "{a} + {c} {mode:?}"
                            );
                        }
                    }
                }
            }
            assert_eq!(last.add_round(one, Rounding::HalfEven).1, Status::ROUNDED);
            assert_eq!(
                last.sub_round(last, Rounding::Floor).0.to_bits(),
                (-<$t>::ZERO).to_bits()
            );
        }};
    }
    check!(Bid32);
    check!(Dpd32);
    check!(Bid64);
    check!(Dpd64);
    check!(Bid128);
    check!(Dpd128);
}
