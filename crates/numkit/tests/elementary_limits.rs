//! Elementary functions next to the exponent limits of every format, where the
//! evaluation changes its method, and with exact results.
//!
//! The references come from mpmath with 600 digits. A final digit places each
//! inexact one on the correct side of every rounding boundary, so that parsing
//! it gives the expected number and conditions.

use numkit::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Rounding, Status,
};

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Down,
    Rounding::Up,
    Rounding::Floor,
    Rounding::Ceiling,
    Rounding::ZeroFiveUp,
];

/// Check every operand that the format holds. Return the number of results
/// and all conditions that they raised.
macro_rules! check {
    ($($name:ident $t:ident;)+) => {$(
        #[test]
        fn $name() {
            let (mut results, mut raised) = (0, Status::EMPTY);
            for line in include_str!("elementary_limits.txt").lines() {
                let [op, x, reference] = line.split(' ').collect::<Vec<_>>()[..] else {
                    panic!("{line}");
                };
                let (x, status) = $t::parse_round(x, Rounding::Down).unwrap();
                if status.intersects(Status::INEXACT | Status::OVERFLOW) {
                    continue;
                }
                for mode in MODES {
                    let (z, flags) = match op {
                        "exp" => x.exp_round(mode),
                        "exp2" => x.exp2_round(mode),
                        "exp_m1" => x.exp_m1_round(mode),
                        "ln" => x.ln_round(mode),
                        "ln_1p" => x.ln_1p_round(mode),
                        "log2" => x.log2_round(mode),
                        "log10" => x.log10_round(mode),
                        "sin" => x.sin_round(mode),
                        "cos" => x.cos_round(mode),
                        "tan" => x.tan_round(mode),
                        "sin_pi" => x.sin_pi_round(mode),
                        "cos_pi" => x.cos_pi_round(mode),
                        "asin" => x.asin_round(mode),
                        "acos" => x.acos_round(mode),
                        "atan" => x.atan_round(mode),
                        "sinh" => x.sinh_round(mode),
                        "cosh" => x.cosh_round(mode),
                        "tanh" => x.tanh_round(mode),
                        "asinh" => x.asinh_round(mode),
                        "acosh" => x.acosh_round(mode),
                        "atanh" => x.atanh_round(mode),
                        _ => {
                            let y = op.strip_prefix("atan2/").unwrap();
                            let (y, status) = $t::parse_round(y, Rounding::Down).unwrap();
                            if status.intersects(Status::INEXACT | Status::OVERFLOW) {
                                continue;
                            }
                            x.atan2_round(y, mode)
                        }
                    };
                    let (want, conditions) = $t::parse_round(reference, mode).unwrap();
                    assert_eq!(
                        (z.to_string(), z.to_bits(), flags),
                        (want.to_string(), want.to_bits(), conditions),
                        "{op}({x}) {mode:?}"
                    );
                    if op == "sin" {
                        let (sin, cos) = x.sin_cos_round(mode);
                        assert_eq!((sin, cos), ((z, flags), x.cos_round(mode)), "{x} {mode:?}");
                    }
                    results += 1;
                    raised |= flags;
                }
            }
            assert!(results > 700, "{results}");
            let all = Status::OVERFLOW | Status::UNDERFLOW | Status::CLAMPED;
            assert!(raised.contains(all), "{raised:?}");
        }
    )+};
}
check! {
    bid32 Bid32;
    bid64 Bid64;
    bid96 Bid96;
    bid128 Bid128;
    bid256 Bid256;
    dpd32 Dpd32;
    dpd64 Dpd64;
    dpd96 Dpd96;
    dpd128 Dpd128;
    dpd256 Dpd256;
}
