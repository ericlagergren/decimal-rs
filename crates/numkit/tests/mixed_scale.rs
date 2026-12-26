//! One-rounding fixed arithmetic with independently chosen scales.

use numkit::{ConversionError, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Rounding};

#[test]
fn all_widths() {
    macro_rules! cases {
        ($t:ident) => {{
            let r = Rounding::HalfEven;
            let price: $t<4> = "1.2300".parse().unwrap();
            let units: $t<3> = "1.004".parse().unwrap();
            let total: $t<2> = price.checked_mul_to(units, r).unwrap();
            assert_eq!(total.to_string(), "1.23");
            let mid: $t<3> = price.checked_mul_to(units, r).unwrap();
            assert_eq!(mid.checked_rescale::<2>(r).unwrap().to_string(), "1.24");
            assert_eq!(mid.rescale_exact::<2>(), Err(ConversionError::Inexact));
            assert_eq!(price.rescale_exact::<2>(), Ok(total));
            let tick: $t<2> = "0.05".parse().unwrap();
            let factor: $t<1> = "0.1".parse().unwrap();
            let d: $t<3> = "0.100".parse().unwrap();
            assert_eq!(tick.checked_mul_div_to(factor, d, r), Ok(tick));
            assert_eq!(
                tick.checked_div_to::<1, 2>(factor, r).unwrap().to_string(),
                "0.50"
            );
            assert_eq!(
                total
                    .checked_round_to_increment(tick, r)
                    .unwrap()
                    .to_string(),
                "1.25"
            );
            assert_eq!(
                tick.checked_round_to_increment($t::ZERO, r),
                Err(ConversionError::Invalid)
            );
            assert_eq!(
                tick.checked_div_to::<1, 0>($t::ZERO, r),
                Err(ConversionError::DivisionByZero)
            );
            let min = $t::<0>::MIN;
            let max = $t::<0>::MAX;
            assert_eq!(min.checked_mul_div_to(min, min, r), Ok(min));
            assert_eq!(max.checked_mul_div_to(max, max, r), Ok(max));
            assert_eq!(
                max.checked_mul_to(max, r),
                Err::<$t<0>, _>(ConversionError::Range)
            );
            let huge = $t::<{ i16::MIN }>::MAX;
            let tiny = $t::<{ i16::MAX }>::MAX;
            assert_eq!(
                huge.checked_div_to::<{ i16::MAX }, 0>(tiny, r),
                Err(ConversionError::Range)
            );
            assert_eq!(
                tiny.checked_div_to::<{ i16::MIN }, 0>(huge, r),
                Ok($t::ZERO)
            );
            assert_eq!(
                tiny.checked_div_to::<{ i16::MIN }, 0>(huge, Rounding::Ceiling)
                    .unwrap()
                    .to_string(),
                "1"
            );
            assert_eq!(
                tiny.checked_neg()
                    .unwrap()
                    .checked_div_to::<{ i16::MIN }, 0>(huge, Rounding::Floor)
                    .unwrap()
                    .to_string(),
                "-1"
            );
        }};
    }
    cases!(Fixed32);
    cases!(Fixed64);
    cases!(Fixed96);
    cases!(Fixed128);
    cases!(Fixed256);
}

#[test]
fn rational_grid() {
    for mode in [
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
    ] {
        for a in -17i64..=17 {
            for b in [-11i64, -2, 1, 3, 10] {
                for d in [2i64, -4, 7, 10] {
                    // Input scales 3, -1 and 2 with output scale -1 divide by 10.
                    let (n, den) = ((a * b * d.signum()).abs(), 10 * d.abs());
                    let (q, r) = (n / den, n % den);
                    let sign = (a * b * d).signum();
                    let up = r != 0
                        && match mode {
                            Rounding::Down => false,
                            Rounding::Up => true,
                            Rounding::Floor => sign < 0,
                            Rounding::Ceiling => sign > 0,
                            Rounding::ZeroFiveUp => q % 5 == 0,
                            Rounding::HalfEven => 2 * r > den || (2 * r == den && q % 2 != 0),
                            Rounding::HalfUp => 2 * r >= den,
                            Rounding::HalfDown => 2 * r > den,
                            Rounding::HalfCeiling => 2 * r > den || (2 * r == den && sign > 0),
                            Rounding::HalfFloor => 2 * r > den || (2 * r == den && sign < 0),
                        };
                    let got: Fixed64<-1> = Fixed64::<3>::from_raw(a)
                        .checked_mul_div_to(
                            Fixed64::<-1>::from_raw(b),
                            Fixed64::<2>::from_raw(d),
                            mode,
                        )
                        .unwrap();
                    assert_eq!(got.raw(), sign * (q + i64::from(up)));
                }
            }
        }
    }
}

#[test]
fn carry_and_ticks() {
    let hi = Fixed32::<1>::MAX;
    assert_eq!(
        hi.checked_round_to_increment(Fixed32::from_raw(2), Rounding::HalfEven),
        Err(ConversionError::Range)
    );
    let v = Fixed64::<2>::from_raw(-125);
    assert_eq!(
        v.checked_round_to_increment(Fixed64::from_raw(50), Rounding::HalfEven)
            .unwrap()
            .raw(),
        -100
    );
    assert_eq!(
        v.checked_round_to_increment(Fixed64::from_raw(-1), Rounding::Down),
        Err(ConversionError::Invalid)
    );
}

#[test]
fn natural_scales_match_full_width_ratio() {
    macro_rules! check {
        ($t:ident) => {{
            let one = "1".parse::<$t<0>>().unwrap();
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
                for a in [
                    $t::<2>::MIN,
                    $t::MAX,
                    $t::ZERO,
                    "0.05".parse().unwrap(),
                    "-0.07".parse().unwrap(),
                ] {
                    for b in [
                        $t::<-1>::MIN,
                        $t::MAX,
                        $t::ZERO,
                        "-10".parse().unwrap(),
                        "20".parse().unwrap(),
                    ] {
                        assert_eq!(
                            a.checked_mul_to::<-1, 1>(b, mode),
                            a.checked_mul_div_to::<-1, 0, 1>(b, one, mode)
                        );
                        assert_eq!(
                            a.checked_div_to::<-1, 3>(b, mode),
                            a.checked_mul_div_to::<0, -1, 3>(one, b, mode)
                        );
                    }
                }
            }
        }};
    }
    check!(Fixed32);
    check!(Fixed64);
    check!(Fixed96);
    check!(Fixed128);
    let x = Fixed64::<{ i16::MIN }>::from_raw(1);
    let y = Fixed64::<{ i16::MAX }>::from_raw(2);
    assert_eq!(
        x.checked_mul_to::<{ i16::MAX }, -1>(y, Rounding::Up),
        Ok(Fixed64::from_raw(2))
    );
    assert_eq!(
        y.checked_mul_to::<1, { i16::MIN }>(Fixed64::from_raw(1), Rounding::Down),
        Ok(Fixed64::ZERO)
    );
}

#[test]
fn compact_product_matches_full_width_cut() {
    // const_mul_to uses the independent wide product + destination fit path.
    macro_rules! compare {
        ($ty:ident, $s:expr, $b:expr, $out:expr) => {{
            type A = $ty<$s>;
            type B = $ty<$b>;
            let inputs = [A::MIN, A::MAX, A::ZERO];
            let factors = [B::MIN, B::MAX, B::ZERO];
            for mode in MODES {
                for a in inputs {
                    for b in factors {
                        assert_eq!(
                            a.checked_mul_to::<$b, $out>(b, mode),
                            a.const_mul_to::<$b, $out>(b, mode),
                            "{} {} {} {} {mode:?}",
                            stringify!($ty),
                            $s,
                            $b,
                            $out,
                        );
                    }
                }
            }
        }};
    }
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
    macro_rules! edges {
        ($ty:ident,$tiny:literal,$overflow:literal) => {{
            compare!($ty, $tiny, -1, 0);
            compare!($ty, $tiny, 1, 1);
            compare!($ty, -$overflow, 1, 0);
            compare!($ty, -$overflow, 0, 0);
            compare!($ty, { i16::MIN }, { i16::MIN }, { i16::MAX });
            compare!($ty, { i16::MAX }, { i16::MAX }, { i16::MIN });
            compare!($ty, 7, -3, 2);
            compare!($ty, 27, 13, 2);
        }};
    }
    edges!(Fixed32, 19, 10);
    edges!(Fixed64, 39, 19);
    edges!(Fixed96, 58, 29);
    edges!(Fixed128, 77, 39);
    for mode in MODES {
        for n in [
            -55,
            -45,
            -25,
            -15,
            -5,
            -1,
            0,
            1,
            5,
            15,
            25,
            45,
            55,
            i128::MAX,
            i128::MIN,
        ] {
            let a = Fixed128::<3>::from_raw(n);
            for raw in [-10, -3, -1, 0, 1, 3, 10, i128::MIN] {
                let b = Fixed128::<0>::from_raw(raw);
                assert_eq!(
                    a.checked_mul_to::<0, 2>(b, mode),
                    a.const_mul_to::<0, 2>(b, mode)
                );
                assert_eq!(
                    a.checked_mul_to::<0, 4>(b, mode),
                    a.const_mul_to::<0, 4>(b, mode)
                );
            }
        }
    }
}
