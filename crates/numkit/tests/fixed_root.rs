//! Compare direct roots at the destination quantum with the wide backend.

use numkit::{
    ConversionError, DecimalConvert, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Rounding,
};

#[test]
fn compact_roots() -> Result<(), ConversionError> {
    for mode in [
        Rounding::HalfEven,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
        Rounding::Down,
        Rounding::Up,
        Rounding::Ceiling,
        Rounding::Floor,
        Rounding::ZeroFiveUp,
    ] {
        for n in [
            -1,
            0,
            1,
            2,
            25,
            26,
            30,
            31,
            99,
            100,
            101,
            i32::MAX as i128,
            u32::MAX as i128,
            u32::MAX as i128 + 1,
            u64::MAX as i128,
            u64::MAX as i128 + 1,
            i128::MAX / 100,
            i128::MAX,
        ] {
            macro_rules! check {
                ($s:expr) => {{
                    let a = Fixed128::<$s>::from_raw(n);
                    let wide = Fixed256::<$s>::from_i128(n);
                    let want = wide
                        .try_sqrt_round(mode)
                        .and_then(|v| Fixed128::<$s>::try_from_exact(&v));
                    assert_eq!(a.try_sqrt_round(mode), want, "{a} {mode:?}");
                    if mode == Rounding::HalfEven {
                        assert_eq!(a.try_sqrt(), want);
                    }
                }};
            }
            check!(0);
            check!(2);
            check!(38);
        }
    }
    assert_eq!(
        Fixed32::<20>::from_raw(1).try_sqrt(),
        Err(ConversionError::Range)
    );
    assert_eq!(Fixed64::<2>::from_raw(12345).try_sqrt()?.raw(), 1111);
    assert_eq!(Fixed96::<2>::from_raw(12345)?.try_sqrt()?.raw(), 1111);
    Ok(())
}

#[test]
fn constants() {
    macro_rules! ieee {
        ($($t:ty),*) => {$({
            const TWO: $t = <$t>::ONE.const_mul_add_mul(<$t>::ONE, <$t>::ONE, <$t>::ONE);
            const ROOT: $t = TWO.sqrt();
            const LOWER: ($t, numkit::Status) = TWO.sqrt_round(Rounding::Floor);
            const CHECKED: Result<$t, ConversionError> = TWO.try_sqrt();
            assert_eq!(CHECKED, Ok(ROOT));
            assert!(LOWER.0 <= ROOT);
            assert_eq!(LOWER.1, numkit::Status::INEXACT | numkit::Status::ROUNDED);
            assert_eq!(Ok(ROOT), "1.4142135623730950488016887242096980785696718753769480731766797379907324784621".parse::<$t>());
        })*};
    }
    ieee!(
        numkit::d32,
        numkit::d64,
        numkit::d96,
        numkit::d128,
        numkit::d256,
        numkit::Dpd32,
        numkit::Dpd64,
        numkit::Dpd96,
        numkit::Dpd128,
        numkit::Dpd256
    );
    macro_rules! fixed {
        ($($t:ty),*) => {$({
            const ROOT: Result<$t, ConversionError> = <$t>::MAX.try_sqrt();
            const FLOOR: Result<$t, ConversionError> = <$t>::MAX.try_sqrt_round(Rounding::Floor);
            assert!(ROOT.is_ok());
            assert_eq!(ROOT, numkit::DecimalRoots::try_sqrt(&<$t>::MAX));
            assert_eq!(FLOOR, numkit::DecimalFixed::try_sqrt_round(&<$t>::MAX,Rounding::Floor));
        })*};
    }
    fixed!(Fixed32<2>,Fixed64<2>,Fixed96<3>,Fixed128<8>,Fixed256<76>,numkit::Numeric<76,64>,
           numkit::Scaled96,numkit::Scaled128,numkit::Scaled256,numkit::Compact64,numkit::DotNetDecimal);
    const NEG: Result<Fixed64<2>, ConversionError> = Fixed64::from_raw(-1).try_sqrt();
    assert_eq!(NEG, Err(ConversionError::NonFinite));
}

#[cfg(feature = "alloc")]
#[test]
fn full_width_integer_oracle() -> Result<(), ConversionError> {
    use numkit::BigUint;
    let mut seed = 21u64;
    for _ in 0..256 {
        let mut words = [0; 4];
        for w in &mut words {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            *w = seed;
        }
        words[3] >>= 1;
        let n = words
            .iter()
            .rev()
            .fold(BigUint::default(), |v, w| (v << 64usize) + *w);
        macro_rules! check {
            ($s:literal) => {{
                let x = Fixed256::<$s>::from_raw(words);
                let m = &n * BigUint::from(10u8).pow($s);
                let q = m.sqrt();
                let rem = &m - &q * &q;
                for (mode, up) in [
                    (Rounding::Floor, false),
                    (Rounding::Ceiling, rem != BigUint::default()),
                    (Rounding::HalfEven, rem > q),
                ] {
                    let raw = x.try_sqrt_round(mode)?.raw();
                    let actual = raw
                        .iter()
                        .rev()
                        .fold(BigUint::default(), |v, w| (v << 64usize) + *w);
                    assert_eq!(actual, &q + u8::from(up));
                }
            }};
        }
        check!(0);
        check!(1);
        check!(37);
        check!(76);
    }
    Ok(())
}

#[test]
fn cube_roots() -> Result<(), Box<dyn std::error::Error>> {
    type T = Fixed64<2>;
    const ROOT: Result<T, ConversionError> = T::from_raw(-800).try_cbrt();
    const DOWN: Result<T, ConversionError> = T::from_raw(-200).try_cbrt_round(Rounding::Floor);
    const UP: Result<T, ConversionError> = T::from_raw(-200).try_cbrt_round(Rounding::Ceiling);
    assert_eq!(ROOT?.raw(), -200);
    assert_eq!(DOWN?.raw(), -126);
    assert_eq!(UP?.raw(), -125);
    const X: numkit::Dpd128 = numkit::Dpd128::NEG_INFINITY.cbrt();
    assert_eq!(X, numkit::Dpd128::NEG_INFINITY);
    const NEG_ZERO: numkit::Bid256 = numkit::Bid256::ZERO.with_sign(true).cbrt();
    assert!(NEG_ZERO.is_sign_negative() && NEG_ZERO.is_zero());
    let (nan, flags) = "-sNaN42"
        .parse::<numkit::d64>()?
        .cbrt_round(Rounding::HalfEven);
    assert_eq!(nan.to_string(), "-NaN42");
    assert_eq!(flags, numkit::Status::INVALID_OPERATION);
    Ok(())
}

#[test]
#[cfg(feature = "alloc")]
fn cube_integer_oracle() -> Result<(), ConversionError> {
    use numkit::BigUint;
    for s in 0..255 {
        let mut words = [0u64; 4];
        let mut n = (BigUint::from(1u8) << 255usize) - 1u8;
        n >>= s as usize;
        for (dest, w) in words.iter_mut().zip(n.iter_u64_digits()) {
            *dest = w;
        }
        macro_rules! check {
            ($scale:literal) => {{
                let x = Fixed256::<$scale>::from_raw(words);
                let m = &n * BigUint::from(10u8).pow(2 * $scale);
                let q = m.cbrt();
                let up = (&q * 2u8 + 1u8).pow(3) < (&m << 3usize);
                let expected = &q + u8::from(up);
                let actual = x
                    .try_cbrt()?
                    .raw()
                    .iter()
                    .rev()
                    .fold(BigUint::default(), |v, w| (v << 64usize) + *w);
                assert_eq!(actual, expected);
            }};
        }
        check!(0);
        check!(1);
        check!(2);
        check!(76);
    }
    Ok(())
}
