//! Literals agree with the runtime parser for every type.

use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128,
    Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96, Scaled128, Scaled256,
    dec,
};

#[test]
fn every_type() {
    macro_rules! check {
        ($($t:ty),+ $(,)?) => {
            $(
                for (x, s) in [
                    (dec!(0 as $t), "0"),
                    (dec!(-12.50 as $t), "-12.50"),
                    (dec!(1_234.5_0 as $t), "1234.50"),
                    (dec!(25e-1 as $t), "2.5"),
                    (dec!(9E0 as $t), "9"),
                    (dec!(7. as $t), "7"),
                ] {
                    assert_eq!(x.to_string(), s.parse::<$t>().unwrap().to_string());
                }
            )+
        };
    }
    check!(
        Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256,
        Fixed32<2>, Fixed64<2>, Fixed96<2>, Fixed128<2>, Fixed256<2>, Numeric<9, 2>,
        Scaled96, Scaled128, Scaled256, Compact64, DotNetDecimal,
    );
}

/// The macro also works where only a constant is allowed.
#[test]
fn constants() {
    const LIMITS: [Fixed64<4>; 2] = [
        dec!(-922_337_203_685_477.5808 as Fixed64<4>),
        dec!(922_337_203_685_477.5807 as Fixed64<4>),
    ];
    assert_eq!(LIMITS, [Fixed64::MIN, Fixed64::MAX]);
}

#[cfg(feature = "alloc")]
#[test]
fn arbitrary_precision() {
    use decimal::Decimal;

    const MAX: Decimal = dec!(340_282_366_920_938_463_463_374_607_431_768_211_455);
    assert_eq!(MAX, Decimal::from(u128::MAX));
    for (x, s) in [
        (dec!(1.200), "1.200"),
        (dec!(-0.00), "-0.00"),
        (dec!(1e-400), "1E-400"),
        (dec!(12e999_999), "1.2E+1000000"),
        (
            dec!(0.00000000000000000000000000000000000000000001),
            "1E-44",
        ),
        (dec!(-5 as Decimal), "-5"),
    ] {
        assert_eq!(x.to_string(), s);
    }
}
