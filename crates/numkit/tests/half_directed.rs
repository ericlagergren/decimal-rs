//! Nearest rounding with ties toward positive or negative infinity.
//!
//! The expected integer is ⌊x + 1/2⌋ or ⌈x − 1/2⌉, computed without the
//! sign and magnitude that the kernels use.

use numkit::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DecimalConvert, DecimalInterchange, Dpd32,
    Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Interval, Numeric,
    Rational64, Rounding, Scaled96, Scaled128, Scaled256, Status,
};

/// Round n/d to an integer for a positive, even d.
fn nearest(n: i128, d: i128, mode: Rounding) -> i128 {
    match mode {
        Rounding::HalfCeiling => (n + d / 2).div_euclid(d),
        Rounding::HalfFloor => -(-n + d / 2).div_euclid(d),
        _ => unreachable!(),
    }
}

const MODES: [Rounding; 2] = [Rounding::HalfCeiling, Rounding::HalfFloor];

/// Values around every midpoint of tenths, hundredths and beyond.
fn numerators() -> impl Iterator<Item = i128> {
    (-60..=60).chain([-1_005, -995, 995, 1_005])
}

#[test]
fn ties_follow_the_number_line() {
    for (x, up, down) in [
        ("2.5", "3", "2"),
        ("-2.5", "-2", "-3"),
        ("0.5", "1", "0"),
        ("-0.5", "-0", "-1"),
        ("2.51", "3", "3"),
        ("-2.51", "-3", "-3"),
        ("2.49", "2", "2"),
        ("-2.49", "-2", "-2"),
    ] {
        let x: Bid64 = x.parse().unwrap();
        for (mode, want) in MODES.into_iter().zip([up, down]) {
            let (z, flags) = x.quantize_round(0, mode);
            assert_eq!(z.to_string(), want, "{x} {mode:?}");
            assert_eq!(flags, Status::INEXACT | Status::ROUNDED);
        }
    }
}

#[test]
fn floating_words() {
    macro_rules! check {
        ($($t:ident)+) => {$(
            for n in numerators() {
                let x: $t = format!("{n}e-1").parse().unwrap();
                for mode in MODES {
                    let want = nearest(n, 10, mode);
                    let z = x.quantize_round(0, mode).0;
                    assert_eq!(z, want.to_string().parse().unwrap(), "{} {x} {mode:?}", stringify!($t));
                    // A product with a discarded digit takes another path.
                    let full = <$t as DecimalInterchange>::DIGITS as u32;
                    let base = 10i128.checked_pow(full - 1).filter(|_| full < 35);
                    let Some(base) = base else { continue };
                    let m = (base + n.abs()) * 10 + 5;
                    let m = if n < 0 { -m } else { m };
                    let (z, _) = $t::parse_round(&m.to_string(), mode).unwrap();
                    let want = nearest(m, 10, mode) * 10;
                    assert_eq!(z, $t::parse_round(&want.to_string(), Rounding::Down).unwrap().0);
                }
            }
        )+};
    }
    check!(Bid32 Bid64 Bid96 Bid128 Bid256 Dpd32 Dpd64 Dpd96 Dpd128 Dpd256);
}

#[test]
fn floating_quotients_and_sums() {
    macro_rules! check {
        ($($t:ident)+) => {$(
            for sign in [1i128, -1] {
                for mode in MODES {
                    // (10^p + 1) / 2 lies halfway between p-digit integers.
                    let p = <$t as DecimalInterchange>::DIGITS as u32;
                    let one: $t = sign.to_string().parse().unwrap();
                    let half: $t = format!("{sign}e-{p}").parse().unwrap();
                    let five: $t = "5".parse().unwrap();
                    let up = (sign > 0) == (mode == Rounding::HalfCeiling);
                    let step = one.add_round(half * five, mode).0;
                    assert_eq!(step != one, up, "{} {sign} {mode:?}", stringify!($t));
                    let fused = half.mul_add_round(five, one, mode).0;
                    assert_eq!(fused, step);
                }
            }
        )+};
    }
    check!(Bid32 Bid64 Bid96 Bid128 Bid256 Dpd32 Dpd64 Dpd96 Dpd128 Dpd256);
}

#[test]
fn fixed_products_and_quotients() {
    macro_rules! check {
        ($($t:ty),+) => {$(
            for n in numerators() {
                let text = |n: i128| format!("{n}e-1").parse::<$t>().unwrap();
                let (x, tenth, ten) = (text(n), text(1), text(100));
                for mode in MODES {
                    let want = text(nearest(n, 10, mode));
                    assert_eq!(x.checked_mul(tenth, mode), Ok(want), "{} {n} {mode:?}", stringify!($t));
                    assert_eq!(x.checked_div(ten, mode), Ok(want), "{} {n} {mode:?}", stringify!($t));
                }
            }
        )+};
    }
    check!(Fixed32<1>, Fixed64<1>, Fixed96<1>, Fixed128<1>, Fixed256<1>);
    check!(Numeric<5, 1>, Numeric<18, 1>, Numeric<30, 1>, Numeric<60, 1>);
}

#[test]
fn runtime_scales() {
    macro_rules! check {
        ($($t:ty),+) => {$(
            for n in numerators() {
                let x: $t = format!("{n}e-1").parse().unwrap();
                for mode in MODES {
                    let want: $t = nearest(n, 10, mode).to_string().parse().unwrap();
                    assert_eq!(x.rescale(0, mode), Ok(want), "{} {n} {mode:?}", stringify!($t));
                }
            }
        )+};
    }
    check!(Compact64, Scaled96, Scaled128, Scaled256);
}

#[test]
fn batches_match_scalars() {
    let xs: Vec<_> = numerators()
        .map(|n| Fixed64::<1>::from_raw(n as i64))
        .collect();
    let tenth = vec![Fixed64::<1>::from_raw(1); xs.len()];
    let mut out = vec![Fixed64::<1>::ZERO; xs.len()];
    for mode in MODES {
        Fixed64::batch_mul(&xs, &tenth, &mut out, mode).unwrap();
        for (x, z) in xs.iter().zip(&out) {
            let want = nearest(x.raw().into(), 10, mode);
            assert_eq!(i128::from(z.raw()), want, "{x} {mode:?}");
        }
    }
}

#[test]
fn rationals() {
    for n in numerators() {
        let x = Rational64::new(n as i64, 2).unwrap();
        for mode in MODES {
            let want = nearest(n, 2, mode);
            assert_eq!(i128::from(x.round(mode).numerator()), want);
            let z = Fixed64::<0>::from_rational_round(x.widen(), mode)
                .unwrap()
                .0;
            assert_eq!(i128::from(z.raw()), want);
        }
    }
}

/// Nearest modes give the usual positive zero for an exact cancellation and
/// overflow to infinity.
#[test]
fn zero_signs_and_overflow() {
    for mode in MODES {
        let zero = Bid64::ONE.sub_round(Bid64::ONE, mode).0;
        assert!(!zero.is_sign_negative());
        assert_eq!(Bid64::MAX.add_round(Bid64::MAX, mode).0, Bid64::INFINITY);
        assert_eq!(
            (-Bid64::MAX).add_round(-Bid64::MAX, mode).0,
            Bid64::NEG_INFINITY
        );
    }
}

#[test]
fn conversions_and_intervals() {
    let x: Bid128 = "-0.125".parse().unwrap();
    let at = |mode| Fixed64::<2>::try_from_rounded(&x, mode).unwrap().raw();
    assert_eq!(MODES.map(at), [-12, -13]);
    let tie = Interval::new(Fixed64::<3>::from_raw(-126), Fixed64::from_raw(-125)).unwrap();
    assert_eq!(
        tie.try_round_to::<Fixed64<2>>(Rounding::HalfCeiling),
        Ok(None)
    );
    let cents = Some(Fixed64::<2>::from_raw(-13));
    assert_eq!(tie.try_round_to(Rounding::HalfFloor), Ok(cents));
}

#[cfg(feature = "alloc")]
#[test]
fn contexts() {
    use numkit::{Context, Decimal, Rational};
    for n in numerators() {
        for mode in MODES {
            let want = nearest(n, 10, mode);
            let x = Decimal::new(n, 1);
            let mut cx = Context::new(40).unwrap().with_rounding(mode);
            assert_eq!(cx.quantize(&x, 0), Decimal::from(want), "{x} {mode:?}");
            let q = Rational::new(n, 10).unwrap();
            assert_eq!(q.to_decimal_scale(0, mode).unwrap().0, Decimal::from(want));
        }
    }
    // Beyond the inline coefficients, with a tie in the last place.
    let long = format!("{}5", "7".repeat(60));
    for (sign, mode, last) in [
        ("", Rounding::HalfCeiling, '8'),
        ("", Rounding::HalfFloor, '7'),
        ("-", Rounding::HalfCeiling, '7'),
        ("-", Rounding::HalfFloor, '8'),
    ] {
        let mut cx = Context::new(60).unwrap().with_rounding(mode);
        let z = cx.parse(&format!("{sign}{long}"));
        assert_eq!(
            z.coefficient().to_string().chars().last(),
            Some(last),
            "{sign} {mode:?}"
        );
    }
}
