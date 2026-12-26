//! A small integer oracle and exceptional cases for both encodings at every width.
use numkit::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Rounding, Status,
};

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::HalfUp,
    Rounding::Up,
    Rounding::Down,
    Rounding::Floor,
    Rounding::Ceiling,
    Rounding::ZeroFiveUp,
];

macro_rules! check {
    ($name:ident, $ty:ty) => {
        #[test]
        fn $name() {
            type D = $ty;
            const X: D = match D::const_parse_quantum("-15.00") {
                Ok(x) => x,
                Err(_) => unreachable!(),
            };
            const Y: D = match D::const_parse_quantum("3.0") {
                Ok(y) => y,
                Err(_) => unreachable!(),
            };
            const Z: (D, Status) = X.const_rem_round(Y, Rounding::HalfEven);
            assert_eq!(Z.0.to_bits(), D::parse_quantum("-0.00").unwrap().to_bits());
            assert_eq!(Z.1, Status::EMPTY);

            let q = |v: &str| D::parse_quantum(v).unwrap();
            let bits = |(v, f): (D, Status)| (v.to_bits(), f);
            // Align integer coefficients independently at min(ea, eb).
            for (a, b) in [(-271i64, 5i64), (817, -9), (-5, -21), (0, 3), (100, 2)] {
                for (ea, eb) in [(-2i32, 0i32), (0, -2), (1, 1), (2, -1)] {
                    let e = ea.min(eb);
                    let m = a * 10i64.pow((ea - e) as u32);
                    let n = b * 10i64.pow((eb - e) as u32);
                    let sign = if a < 0 { "-" } else { "" };
                    let want = q(&format!("{sign}{}e{e}", (m % n).unsigned_abs()));
                    let x = q(&format!("{a}e{ea}"));
                    let y = q(&format!("{b}e{eb}"));
                    for mode in MODES {
                        assert_eq!(
                            bits(x.const_rem_round(y, mode)),
                            (want.to_bits(), Status::EMPTY)
                        );
                    }
                    assert_eq!((x % y).to_bits(), want.to_bits());
                }
            }

            for (x, y) in [
                (D::MIN_POSITIVE_SUBNORMAL, D::ONE),
                (D::MAX, D::MIN_POSITIVE_SUBNORMAL),
                (D::ZERO, D::ZERO),
                (D::ONE, D::ZERO),
                (q("-0.0"), q("2.00")),
                (D::INFINITY, D::ONE),
                (X, D::NEG_INFINITY),
                ("-NaN37".parse::<D>().unwrap(), Y),
                (X, "sNaN41".parse::<D>().unwrap()),
            ] {
                for mode in MODES {
                    assert_eq!(bits(x.const_rem_round(y, mode)), bits(x.rem_round(y, mode)));
                }
                assert_eq!(x.const_rem(y).to_bits(), (x % y).to_bits());
            }
        }
    };
}
check!(bid32, Bid32);
check!(bid64, Bid64);
check!(bid96, Bid96);
check!(bid128, Bid128);
check!(bid256, Bid256);
check!(dpd32, Dpd32);
check!(dpd64, Dpd64);
check!(dpd96, Dpd96);
check!(dpd128, Dpd128);
check!(dpd256, Dpd256);
