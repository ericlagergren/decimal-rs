//! Fixed-point layouts and IEEE interchange regressions.

use core::mem::size_of;

#[cfg(feature = "alloc")]
use numkit::Decimal;
use numkit::{
    Bid32, Bid64, Bid128, ConversionError, DotNetDecimal, Dpd, Fixed64, Fixed96, Fixed128,
    Rounding, Status,
};

#[test]
fn physical_widths() {
    assert_eq!(
        [size_of::<Bid32>(), size_of::<Bid64>(), size_of::<Bid128>()],
        [4, 8, 16]
    );
    assert_eq!(
        [
            size_of::<Fixed64<2>>(),
            size_of::<Fixed96<2>>(),
            size_of::<Fixed128<2>>()
        ],
        [8, 12, 16]
    );
    assert_eq!(size_of::<DotNetDecimal>(), 16)
}

#[test]
fn fixed_boundaries() {
    type Money = Fixed64<2>;
    assert_eq!("12.50".parse::<Money>().unwrap().raw(), 1250);
    assert_eq!("12.501".parse::<Money>(), Err(ConversionError::Inexact));
    assert_eq!(
        Money::from_raw(i64::MAX).checked_add(Money::from_raw(1)),
        Err(ConversionError::Range)
    );
    assert_eq!(
        Money::from_raw(1).checked_div(Money::default(), Rounding::Down),
        Err(ConversionError::DivisionByZero)
    );
    for (mode, want) in [
        (Rounding::Down, -2),
        (Rounding::Up, -3),
        (Rounding::HalfEven, -2),
        (Rounding::HalfUp, -3),
        (Rounding::HalfDown, -2),
        (Rounding::HalfCeiling, -2),
        (Rounding::HalfFloor, -3),
        (Rounding::Floor, -3),
        (Rounding::Ceiling, -2),
        (Rounding::ZeroFiveUp, -2),
    ] {
        assert_eq!(
            Money::from_raw(-5)
                .checked_div(Money::from_raw(200), mode)
                .unwrap()
                .raw(),
            want
        );
    }
    type Wide = Fixed96<8>;
    assert_eq!(Wide::from_raw(-(1 << 95)).unwrap().raw(), -(1 << 95));
    assert_eq!(Wide::from_raw(1 << 95), Err(ConversionError::Range));
    assert_eq!(Wide::from_raw(-(1 << 95) - 1), Err(ConversionError::Range));
    assert_eq!(Wide::from_raw(1).unwrap().to_string(), "0.00000001");
    assert!(Wide::from_raw(-1).unwrap() < Wide::default());
    type Huge = Fixed128<38>;
    let min = Huge::from_raw(i128::MIN);
    let one = Huge::from_raw(10i128.pow(38));
    assert_eq!(min.checked_mul(one, Rounding::HalfEven), Ok(min));
    assert_eq!(min.checked_div(one, Rounding::HalfEven), Ok(min));
    assert_eq!(
        min.checked_div(Huge::from_raw(-one.raw()), Rounding::Down),
        Err(ConversionError::Range)
    );
    assert_eq!(min.checked_rem(Huge::from_raw(-1)), Ok(Huge::default()));
}

#[test]
fn net_layout_and_scale() {
    let x = "-12.340".parse::<DotNetDecimal>().unwrap();
    assert_eq!(x.to_bits(), [12340, 0, 0, 0x80030000]);
    assert_eq!(
        DotNetDecimal::from_bits(x.to_bits()).unwrap().to_string(),
        "-12.340"
    );
    for flags in [1, 1 << 24, 29 << 16, 0x7fff_ffff] {
        assert_eq!(
            DotNetDecimal::from_bits([0, 0, 0, flags]),
            Err(ConversionError::Invalid)
        )
    }
    assert_eq!(
        DotNetDecimal::new(true, 0, 28).unwrap().to_string(),
        "-0.0000000000000000000000000000"
    );
    let max = DotNetDecimal::new(false, DotNetDecimal::MAX_COEFFICIENT, 0).unwrap();
    assert_eq!(max.to_string(), "79228162514264337593543950335");
    assert_eq!(
        max.checked_add("1".parse().unwrap()),
        Err(ConversionError::Range)
    );
    assert_eq!(max.checked_div(max).unwrap().to_string(), "1");
    assert_eq!(max.checked_mul("0.1".parse().unwrap()).unwrap().scale(), 1);
    #[cfg(feature = "alloc")]
    assert_eq!(
        DotNetDecimal::round_from(&"1.5e-28".parse().unwrap(), Rounding::HalfEven)
            .unwrap()
            .coefficient(),
        2
    );
    assert_eq!(
        "1".parse::<DotNetDecimal>()
            .unwrap()
            .checked_div("3".parse().unwrap())
            .unwrap()
            .to_string(),
        "0.3333333333333333333333333333"
    );
}

#[test]
fn decimal_interchange() {
    assert_eq!(Bid32::ONE.to_bits(), 0x32800001);
    assert_eq!(Bid64::ONE.to_bits(), 0x31c0000000000001);
    assert_eq!(Bid128::ONE.to_bits(), 0x30400000000000000000000000000001);
    assert_eq!(
        Bid64::from_dpd_bits(0xa2300000000003d0).to_string(),
        "-7.50"
    );
    assert_eq!(
        "-7.50".parse::<Bid64>().unwrap().to_dpd_bits(),
        0xa2300000000003d0
    );
    let redundant = Dpd(0x77ffff3fcff3fcffu64);
    assert_eq!((-redundant).0, 0xf7ffff3fcff3fcff);
    assert_eq!(redundant.decode().to_dpd_bits(), 0x77fcff3fcff3fcff);
    for x in [
        "-0",
        "NaN555",
        "-sNaN777",
        "-Infinity",
        "-1E-398",
        "9.999999999999999E+384",
        "1.00",
        "-9.95",
    ] {
        let v = x.parse::<Bid64>().unwrap();
        assert_eq!(v.to_string(), x);
        assert_eq!(Bid64::from_dpd_bits(v.to_dpd_bits()).to_bits(), v.to_bits())
    }
    assert_eq!(Bid32::MIN_POSITIVE_SUBNORMAL.to_string(), "1E-101");
    assert_eq!(Bid128::SNAN.to_string(), "sNaN");
    assert!(Bid32::NEG_INFINITY.is_sign_negative());
    assert!(Bid64::NAN.is_nan());
    assert_eq!(Bid128::INFINITY.abs(), Bid128::INFINITY);
}

#[test]
fn decimal_rounding() {
    let a = Bid32::ONE;
    let b = "3".parse::<Bid32>().unwrap();
    let (z, f) = a.div_round(b, Rounding::Ceiling);
    assert_eq!(z.to_string(), "0.3333334");
    assert_eq!(f, Status::INEXACT | Status::ROUNDED);
    let max = "9.999999E+96".parse::<Bid32>().unwrap();
    let (z, f) = max.add_round(max, Rounding::Down);
    assert_eq!(z, max);
    assert_eq!(f, Status::OVERFLOW | Status::INEXACT | Status::ROUNDED);
    #[cfg(feature = "alloc")]
    assert_eq!(
        Bid32::try_from(&Decimal::from(12345678)),
        Err(ConversionError::Inexact)
    );
    assert_eq!(max.mul_add("2".parse::<Bid32>().unwrap(), -max), max);
    assert_eq!(Bid32::ONE / Bid32::ZERO, Bid32::INFINITY);
    assert_eq!(Bid128::ONE.sqrt(), Bid128::ONE);
}

#[test]
fn declet_round_trips() {
    for i in 0..1024 {
        let raw = 0x22500000u32 | i;
        let d = Bid32::from_dpd_bits(raw);
        let canonical = d.to_dpd_bits();
        assert_eq!(Bid32::from_dpd_bits(canonical).to_bits(), d.to_bits());
        assert_eq!(canonical == raw, i & 110 != 110 || i & 768 == 0)
    }
}

#[test]
fn interchange_limits() {
    use numkit::prelude::{d32, d64, d128};

    assert_eq!((d32::DIGITS, d32::EMIN, d32::EMAX), (7, -95, 96));
    assert_eq!((d64::DIGITS, d64::EMIN, d64::EMAX), (16, -383, 384));
    assert_eq!((d128::DIGITS, d128::EMIN, d128::EMAX), (34, -6143, 6144));

    assert_eq!(d32::MAX_COEFFICIENT, 9_999_999);
    assert_eq!(d64::MAX_COEFFICIENT, 9_999_999_999_999_999);
    assert_eq!(d128::MAX_COEFFICIENT.to_string(), "9".repeat(34));
}
