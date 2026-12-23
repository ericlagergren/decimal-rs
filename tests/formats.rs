use core::mem::size_of;
use decimal::{
    ConversionError as E, Decimal as D, Decimal128, Decimal32, Decimal64, DotNetDecimal as Net,
    Dpd, Fixed128, Fixed64, Fixed96, Rounding as R, Status as S,
};

#[test]
fn physical_widths() {
    assert_eq!(
        [
            size_of::<Decimal32>(),
            size_of::<Decimal64>(),
            size_of::<Decimal128>()
        ],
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
    assert_eq!(size_of::<Net>(), 16)
}
#[test]
fn fixed_boundaries() {
    type Money = Fixed64<2>;
    assert_eq!("12.50".parse::<Money>().unwrap().raw(), 1250);
    assert_eq!("12.501".parse::<Money>(), Err(E::Inexact));
    assert_eq!(
        Money::from_raw(i64::MAX).checked_add(Money::from_raw(1)),
        Err(E::Range)
    );
    assert_eq!(
        Money::from_raw(1).checked_div(Money::default(), R::Down),
        Err(E::DivisionByZero)
    );
    for (mode, want) in [
        (R::Down, -2),
        (R::Up, -3),
        (R::HalfEven, -2),
        (R::HalfUp, -3),
        (R::HalfDown, -2),
        (R::Floor, -3),
        (R::Ceiling, -2),
        (R::ZeroFiveUp, -2),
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
    assert_eq!(Wide::from_raw(1 << 95), Err(E::Range));
    assert_eq!(Wide::from_raw(-(1 << 95) - 1), Err(E::Range));
    assert_eq!(Wide::from_raw(1).unwrap().to_string(), "0.00000001");
    assert!(Wide::from_raw(-1).unwrap() < Wide::default());
    type Huge = Fixed128<38>;
    let min = Huge::from_raw(i128::MIN);
    let one = Huge::from_raw(10i128.pow(38));
    assert_eq!(min.checked_mul(one, R::HalfEven), Ok(min));
    assert_eq!(min.checked_div(one, R::HalfEven), Ok(min));
    assert_eq!(
        min.checked_div(Huge::from_raw(-one.raw()), R::Down),
        Err(E::Range)
    );
    assert_eq!(min.checked_rem(Huge::from_raw(-1)), Ok(Huge::default()));
}
#[test]
fn net_layout_and_scale() {
    let x = "-12.340".parse::<Net>().unwrap();
    assert_eq!(x.to_bits(), [12340, 0, 0, 0x80030000]);
    assert_eq!(Net::from_bits(x.to_bits()).unwrap().to_string(), "-12.340");
    for flags in [1, 1 << 24, 29 << 16, 0x7fff_ffff] {
        assert_eq!(Net::from_bits([0, 0, 0, flags]), Err(E::Invalid))
    }
    assert_eq!(
        Net::new(true, 0, 28).unwrap().to_string(),
        "-0.0000000000000000000000000000"
    );
    let max = Net::new(false, Net::MAX_COEFFICIENT, 0).unwrap();
    assert_eq!(max.to_string(), "79228162514264337593543950335");
    assert_eq!(max.checked_add("1".parse().unwrap()), Err(E::Range));
    assert_eq!(max.checked_div(max).unwrap().to_string(), "1");
    assert_eq!(max.checked_mul("0.1".parse().unwrap()).unwrap().scale(), 1);
    assert_eq!(
        Net::round_from(&"1.5e-28".parse().unwrap(), R::HalfEven)
            .unwrap()
            .coefficient(),
        2
    );
    assert_eq!(
        "1".parse::<Net>()
            .unwrap()
            .checked_div("3".parse().unwrap())
            .unwrap()
            .to_string(),
        "0.3333333333333333333333333333"
    );
}
#[test]
fn decimal_interchange() {
    assert_eq!(Decimal32::ONE.to_bits(), 0x32800001);
    assert_eq!(Decimal64::ONE.to_bits(), 0x31c0000000000001);
    assert_eq!(
        Decimal128::ONE.to_bits(),
        0x30400000000000000000000000000001
    );
    assert_eq!(
        Decimal64::from_dpd_bits(0xa2300000000003d0).to_string(),
        "-7.50"
    );
    assert_eq!(
        "-7.50".parse::<Decimal64>().unwrap().to_dpd_bits(),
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
        let v = x.parse::<Decimal64>().unwrap();
        assert_eq!(v.to_string(), x);
        assert_eq!(
            Decimal64::from_dpd_bits(v.to_dpd_bits()).to_bits(),
            v.to_bits()
        )
    }
    assert_eq!(Decimal32::MIN_POSITIVE_SUBNORMAL.to_string(), "1E-101");
    assert_eq!(Decimal128::SNAN.to_string(), "sNaN");
    assert!(Decimal32::NEG_INFINITY.is_sign_negative());
    assert!(Decimal64::NAN.is_nan());
    assert_eq!(Decimal128::INFINITY.abs(), Decimal128::INFINITY);
}
#[test]
fn decimal_rounding() {
    let a = Decimal32::ONE;
    let b = "3".parse::<Decimal32>().unwrap();
    let (z, f) = a.div_round(b, R::Ceiling);
    assert_eq!(z.to_string(), "0.3333334");
    assert_eq!(f, S::INEXACT | S::ROUNDED);
    let max = "9.999999E+96".parse::<Decimal32>().unwrap();
    let (z, f) = max.add_round(max, R::Down);
    assert_eq!(z, max);
    assert_eq!(f, S::OVERFLOW | S::INEXACT | S::ROUNDED);
    assert_eq!(Decimal32::try_from(&D::from(12345678)), Err(E::Inexact));
    assert_eq!(max.mul_add("2".parse().unwrap(), -max), max);
    assert_eq!(Decimal32::ONE / Decimal32::ZERO, Decimal32::INFINITY);
    assert_eq!(Decimal128::ONE.sqrt(), Decimal128::ONE);
}
#[test]
fn declet_round_trips() {
    for i in 0..1024 {
        let raw = 0x22500000u32 | i;
        let d = Decimal32::from_dpd_bits(raw);
        let canonical = d.to_dpd_bits();
        assert_eq!(Decimal32::from_dpd_bits(canonical).to_bits(), d.to_bits());
        assert_eq!(canonical == raw, i & 110 != 110 || i & 768 == 0)
    }
}
