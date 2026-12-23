//! The public bound accepts all crate representations, including raw DPD.
use decimal::{
    Bid32, Bid64, Bid96, Bid128, Compact64, DecimalConvert, DecimalOperand, DotNetDecimal, Dpd,
    Dpd32, Dpd64, Dpd96, Dpd128, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
};

fn check(x: &impl DecimalOperand) {
    assert_eq!(Fixed64::<2>::try_from_exact(x), Ok(Fixed64::from_raw(125)));
    #[cfg(feature = "alloc")]
    assert_eq!(x.as_decimal().as_ref(), &decimal::Decimal::new(125, 2));
}

#[test]
fn generic_bound() {
    macro_rules! operands {
        ($($t:ty),+) => {$(
            check(&"1.25".parse::<$t>().unwrap());
        )+};
    }
    operands!(
        Bid32,
        Bid64,
        Bid96,
        Bid128,
        Dpd32,
        Dpd64,
        Dpd96,
        Dpd128,
        Fixed32<2>,
        Fixed64<2>,
        Fixed96<2>,
        Fixed128<2>,
        Fixed256<2>,Numeric<5,2>,
        Scaled96,
        Scaled128,
        Scaled256,
        Compact64,
        DotNetDecimal
    );
    check(&Dpd::<u32>::from("1.25".parse::<Bid32>().unwrap()));
    check(&Dpd::<u64>::from("1.25".parse::<Bid64>().unwrap()));
    check(&Dpd::<u128>::from("1.25".parse::<Bid128>().unwrap()));
    #[cfg(feature = "alloc")]
    check(&decimal::Decimal::new(125, 2));
}
