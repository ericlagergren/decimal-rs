//! Check all 441 bounded source/destination pairs against trait dispatch.
use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConstOperand, ConversionError, DecimalConvert,
    DecimalOperand, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96,
    Fixed128, Fixed256, Numeric, Rounding, Scaled96, Scaled128, Scaled256, Status,
};

macro_rules! formats {
    ($run:ident) => {
        $run!(Bid32,Bid64,Bid96,Bid128,Bid256,Dpd32,Dpd64,Dpd96,Dpd128,Dpd256,
        Fixed32<2>,Fixed64<-1>,Fixed96<8>,Fixed128<5>,Fixed256<38>,Scaled96,Scaled128,Scaled256,
        Numeric<19,2>,Compact64,DotNetDecimal);
    };
}

fn destinations(x: &impl DecimalOperand, c: ConstOperand) {
    macro_rules! check {
        ($($t:ty),+) => {$({
            assert_eq!(<$t>::const_from_exact(c),<$t>::try_from_exact(x));
            for mode in [Rounding::HalfEven,Rounding::Down,Rounding::Ceiling,Rounding::ZeroFiveUp] {
                assert_eq!(<$t>::const_from_rounded(c,mode),<$t>::try_from_rounded(x,mode));
            }
        })+};
    }
    formats!(check);
}

#[test]
fn finite() {
    macro_rules! source {
        ($($t:ty),+) => {$({
            type T=$t;
            const C:ConstOperand=T::MIN.const_operand();
            const BACK:Result<T,ConversionError>=T::const_from_exact(C);
            assert_eq!(BACK,Ok(T::MIN));
            for v in [T::MIN,T::ZERO,T::MAX] {
                destinations(&v,v.const_operand());
            }
        })+};
    }
    formats!(source);
    const X: Fixed64<3> = Fixed64::from_raw(-12345);
    const Y: Result<Fixed32<2>, ConversionError> =
        Fixed32::const_from_rounded(X.const_operand(), Rounding::HalfEven);
    assert_eq!(Y, Ok(Fixed32::from_raw(-1234)));
    destinations(&X, X.const_operand());
}

#[test]
fn status_and_specials() -> Result<(), Box<dyn std::error::Error>> {
    const ZERO: (Dpd32, Status) =
        Dpd32::const_from_with_status(Bid256::ZERO.with_sign(true).const_operand(), Rounding::Up);
    assert!(ZERO.0.is_sign_negative() && ZERO.0.is_zero());
    assert_eq!(ZERO.1, Status::EMPTY);
    let payload = "-sNaN123456789012345678901234567890123456789012345678901234567890123456789"
        .parse::<Dpd256>()?;
    assert_eq!(
        Bid32::const_from_exact(payload.const_operand()),
        Err(ConversionError::Inexact)
    );
    assert_eq!(
        Fixed32::<0>::const_from_exact(payload.const_operand()),
        Err(ConversionError::NonFinite)
    );
    for v in [
        payload,
        Dpd256::SNAN,
        Dpd256::NAN,
        Dpd256::NEG_INFINITY,
        Dpd256::MAX,
        Dpd256::MIN_POSITIVE_SUBNORMAL,
    ] {
        macro_rules! ieee {
            ($($t:ty),+) => {$({
                let (z,s)=<$t>::const_from_with_status(v.const_operand(),Rounding::HalfEven);
                let (a,b)=<$t>::try_from_with_status(&v,Rounding::HalfEven)?;
                assert_eq!((z.to_bits(),s),(a.to_bits(),b));
            })+};
        }
        ieee!(
            Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
        );
    }
    Ok(())
}
