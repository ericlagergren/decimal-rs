//! Rounding boundaries and an independent interval oracle for IEEE functions.
#![cfg(test)]

use core::{fmt::Debug, str::FromStr};

use numkit::{
    Bid32, Bid64, Bid128, Bid256, DecimalExpRound, DecimalHyperbolicRound, DecimalTrigRound, Dpd32,
    Dpd64, Dpd128, Dpd256, Rounding, Status,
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

#[test]
fn endpoints() {
    macro_rules! check {
        ($t:ty) => {{
            let one = <$t>::ONE;
            let zero = <$t>::ZERO;
            let inf = <$t>::INFINITY;
            let tiny = <$t>::MIN_POSITIVE_SUBNORMAL;
            let rounded = Status::INEXACT | Status::ROUNDED;
            let underflow = rounded | Status::SUBNORMAL | Status::UNDERFLOW;
            for r in MODES {
                assert_eq!(zero.exp_round(r), (one, Status::EMPTY));
                assert_eq!(one.ln_round(r), (zero, Status::EMPTY));
                assert_eq!((-zero).log10_round(r), (-inf, Status::DIVISION_BY_ZERO));
                assert_eq!((-one).ln_1p_round(r), (-inf, Status::DIVISION_BY_ZERO));
                assert_eq!((-one).atanh_round(r), (-inf, Status::DIVISION_BY_ZERO));
                assert_eq!((-one).ln_round(r).1, Status::INVALID_OPERATION);
                assert_eq!(inf.sin_round(r).1, Status::INVALID_OPERATION);
                assert_eq!((-inf).exp_round(r), (zero, Status::EMPTY));
                assert_eq!((-inf).tanh_round(r), (-one, Status::EMPTY));
                assert_eq!((-zero).sin_round(r).0.to_bits(), (-zero).to_bits());
                assert_eq!(one.sin_pi_round(r), (zero, Status::EMPTY));
                assert_eq!(one.cos_pi_round(r), (-one, Status::EMPTY));
                let half = "0.5".parse::<$t>().unwrap();
                assert_eq!(half.log2_round(r), (-one, Status::EMPTY));
                assert_eq!((-one).exp2_round(r), (half, Status::EMPTY));
                let snan = "-sNaN42".parse::<$t>().unwrap();
                let qnan = "-NaN42".parse::<$t>().unwrap();
                let (z, f) = snan.cos_round(r);
                assert_eq!(z.to_bits(), qnan.to_bits());
                assert_eq!(f, Status::INVALID_OPERATION);
                assert_eq!(qnan.exp_round(r).1, Status::EMPTY);
            }
            assert_eq!(tiny.exp_round(Rounding::Ceiling), (one.next_up(), rounded));
            assert_eq!(
                (-tiny).exp_round(Rounding::Floor),
                (one.next_down(), rounded)
            );
            assert_eq!(tiny.cos_round(Rounding::Down), (one.next_down(), rounded));
            assert_eq!(
                tiny.sin_round(Rounding::Floor),
                (zero, underflow | Status::CLAMPED)
            );
            assert_eq!(tiny.sin_round(Rounding::HalfEven), (tiny, underflow));
            assert_eq!(
                tiny.tan_round(Rounding::Ceiling),
                (tiny.next_up(), underflow)
            );
            assert_eq!(tiny.ln_1p_round(Rounding::Up), (tiny, underflow));
            assert_eq!((-tiny).exp_m1_round(Rounding::Floor), (-tiny, underflow));
            assert_eq!(tiny.atan2_round(one, Rounding::Up), (tiny, underflow));
            assert_eq!(
                <$t>::MAX.tanh_round(Rounding::Down),
                (one.next_down(), rounded)
            );
            let min = <$t>::MIN_POSITIVE;
            assert_eq!(min.sin_round(Rounding::HalfEven), (min, underflow));
            assert_eq!(min.tan_round(Rounding::HalfEven), (min, rounded));
            let (v, f) = <$t>::MAX.exp_round(Rounding::Down);
            assert_eq!(v, <$t>::MAX);
            assert_eq!(f, rounded | Status::OVERFLOW);
        }};
    }
    check!(Bid32);
    check!(Bid64);
    check!(Bid128);
    check!(Dpd32);
    check!(Dpd64);
    check!(Dpd128);
    check!(Bid256);
    check!(Dpd256);
}

fn compare<T>(op: &str, x: &str, r: Rounding, expected: &str)
where
    T: DecimalExpRound + DecimalTrigRound + DecimalHyperbolicRound + FromStr + Debug,
    T::Err: Debug,
{
    let arg = x.parse::<T>().unwrap();
    let (z, flags) = match op {
        "exp" => arg.exp_round(r),
        "exp2" => arg.exp2_round(r),
        "expm1" => arg.exp_m1_round(r),
        "log" => arg.ln_round(r),
        "log2" => arg.log2_round(r),
        "log10" => arg.log10_round(r),
        "log1p" => arg.ln_1p_round(r),
        "sin" => arg.sin_round(r),
        "cos" => arg.cos_round(r),
        "tan" => arg.tan_round(r),
        "sinpi" => arg.sin_pi_round(r),
        "cospi" => arg.cos_pi_round(r),
        "asin" => arg.asin_round(r),
        "acos" => arg.acos_round(r),
        "atan" => arg.atan_round(r),
        name if name.starts_with("atan2/") => {
            let (_, second) = name.split_once('/').unwrap();
            arg.atan2_round(second.parse::<T>().unwrap(), r)
        }
        "sinh" => arg.sinh_round(r),
        "cosh" => arg.cosh_round(r),
        "tanh" => arg.tanh_round(r),
        "asinh" => arg.asinh_round(r),
        "acosh" => arg.acosh_round(r),
        "atanh" => arg.atanh_round(r),
        _ => panic!("unknown operation {op}"),
    };
    let (value, mask) = expected.split_once(':').unwrap();
    let want = value.parse::<T>().unwrap();
    let mask = mask.parse::<u16>().unwrap();
    let mut status = Status::EMPTY;
    for (i, flag) in [
        (0, Status::CLAMPED),
        (5, Status::INEXACT),
        (7, Status::OVERFLOW),
        (8, Status::ROUNDED),
        (9, Status::SUBNORMAL),
        (10, Status::UNDERFLOW),
    ] {
        if mask & (1 << i) != 0 {
            status |= flag;
        }
    }
    assert_eq!(
        (z, z.is_sign_negative(), flags),
        (want, want.is_sign_negative(), status),
        "{op}({x}) p={} {r:?}, expected {expected}",
        T::DIGITS
    );
}

#[test]
#[ignore = "requires vectors from tools/transcendental.py"]
fn mpfr() {
    let data = std::fs::read_to_string(std::env::var("MPFR_VECTORS").unwrap()).unwrap();
    let mut checked = 0;
    for row in data.lines() {
        let mut parts = row.split_whitespace();
        let p = parts.next().unwrap();
        let op = parts.next().unwrap();
        let x = parts.next().unwrap();
        for mode in MODES {
            let want = parts.next().unwrap();
            match p {
                "7" => {
                    compare::<Bid32>(op, x, mode, want);
                    compare::<Dpd32>(op, x, mode, want);
                }
                "16" => {
                    compare::<Bid64>(op, x, mode, want);
                    compare::<Dpd64>(op, x, mode, want);
                }
                "34" => {
                    compare::<Bid128>(op, x, mode, want);
                    compare::<Dpd128>(op, x, mode, want);
                }
                "70" => {
                    compare::<Bid256>(op, x, mode, want);
                    compare::<Dpd256>(op, x, mode, want);
                }
                _ => panic!("unknown precision {p}"),
            }
            checked += 2;
        }
        assert!(parts.next().is_none());
    }
    assert_eq!(checked, 278_640);
    println!("Checked {checked} results and status masks against MPFR and libmpdec");
}
