//! Concrete classification must work without a trait import in const contexts.
use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
};

#[test]
fn classify_every_width() {
    macro_rules! check {
        ($($ty:ty),+ $(,)?) => {$({
            type T = $ty;
            const X: T = T::ZERO;
            const _: () = {
                assert!(X.is_zero() && X.is_finite() && X.is_integer());
                assert!(!X.is_sign_negative() && !X.is_nan() && !X.is_infinite() && !X.is_signaling());
                assert!(X.same_quantum(&X) && X.precision() == 1 && X.adjusted() == X.exponent());
            };
            for x in [T::MIN,T::MAX,X] {
                assert_eq!(x.exponent(), decimal::DecimalClassify::exponent(&x));
                assert_eq!(x.adjusted(), decimal::DecimalClassify::adjusted(&x));
                assert_eq!(x.is_integer(), decimal::DecimalClassify::is_integer(&x));
                assert_eq!(x.same_quantum(&X), decimal::DecimalClassify::same_quantum(&x,&X));
            }
        })+};
    }
    check!(Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256,
        Fixed32<2>, Fixed64<-2>, Fixed96<0>, Fixed128<3>, Fixed256<76>, Numeric<38,4>,
        Compact64, Scaled96, Scaled128, Scaled256, DotNetDecimal);
    const _: () = {
        assert!(Bid256::NAN.same_quantum(&Bid256::SNAN));
        assert!(Dpd64::NEG_INFINITY.same_quantum(&Dpd64::INFINITY));
        assert!(!Dpd128::NAN.same_quantum(&Dpd128::ZERO));
        assert!(!Bid32::INFINITY.is_integer());
        assert!(!Scaled128::new(1, i32::MAX).is_integer());
        assert!(Scaled256::from_i128(1, i32::MIN).adjusted() == 2147483648);
    };
}

#[test]
fn signs_and_quantum() -> Result<(), ConversionError> {
    macro_rules! check {
        ($($ty:ty),+ $(,)?) => {$({
            type T = $ty;
            const KEEP: Result<T, ConversionError> = T::MIN.checked_copy_sign(T::MIN);
            const ABS: Result<T, ConversionError> = T::MIN.checked_abs();
            assert_eq!(KEEP, Ok(T::MIN));
            assert_eq!(ABS, decimal::DecimalArithmetic::try_abs(&T::MIN));
            assert_eq!(T::MAX.checked_copy_sign(T::MIN), T::MAX.checked_neg());
        })+};
    }
    check!(Fixed32<0>,Fixed64<2>,Fixed96<2>,Fixed128<0>,Fixed256<2>,Numeric<76,2>,
        Scaled96,Scaled128,Scaled256,Compact64,DotNetDecimal);
    let z = DotNetDecimal::new(true, 0, 28)?;
    assert_eq!(z.checked_neg()?.to_bits(), [0, 0, 0, 28 << 16]);
    assert_eq!(z.checked_abs()?.scale(), 28);
    assert!(DotNetDecimal::ZERO.checked_copy_sign(z)?.is_sign_negative());
    Ok(())
}
