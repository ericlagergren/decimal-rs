//! Check compile-time order and one-step movement against the spacing API.
use core::cmp::Ordering;

use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DecimalClassify, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
};

macro_rules! bounded {
    ($t:ty) => {{
        type T = $t;
        const CMP: Ordering = T::MIN.total_cmp(&T::MAX);
        const MAG: Ordering = T::MIN.total_cmp_abs(&T::ZERO);
        assert_eq!(CMP, Ordering::Less);
        assert_eq!(MAG, Ordering::Greater);
        assert_eq!(MAG, DecimalClassify::total_cmp_abs(&T::MIN, &T::ZERO));
        let ordered = [T::MIN, T::ZERO, T::MAX];
        for (i, x) in ordered.iter().enumerate() {
            for (j, y) in ordered.iter().enumerate() {
                assert_eq!(x.total_cmp(y), i.cmp(&j));
            }
        }
    }};
}

#[test]
fn fixed_order() {
    bounded!(Fixed32<0>);
    bounded!(Fixed64<-1>);
    bounded!(Fixed96<2>);
    bounded!(Fixed128<3>);
    bounded!(Fixed256<0>);
    bounded!(Numeric<38,1>);
    bounded!(Numeric<76,2>);
    bounded!(Compact64);
    bounded!(Scaled96);
    bounded!(Scaled128);
    bounded!(Scaled256);
    bounded!(DotNetDecimal);
    const FINE: Scaled256 = Scaled256::from_i128(-100, 2);
    const COARSE: Scaled256 = Scaled256::from_i128(-10, 1);
    const CMP: Ordering = FINE.total_cmp(&COARSE);
    assert_eq!(FINE, COARSE);
    assert_eq!(CMP, Ordering::Greater);
    assert_eq!(DecimalClassify::total_cmp(&FINE, &COARSE), CMP);
    assert_eq!(
        DecimalClassify::total_cmp_abs(&FINE, &COARSE),
        Ordering::Less
    );
    let tiny = Scaled256::from_i128(1, i32::MAX);
    let large = Scaled256::from_i128(1, i32::MIN);
    assert_eq!(tiny.total_cmp(&large), Ordering::Less);
    let one = Scaled256::from_i128(1, 0);
    let fine: Scaled256 = format!("1.{}", "0".repeat(76)).parse().unwrap();
    assert_eq!(one, fine);
    assert_eq!(one.total_cmp(&fine), Ordering::Greater);
}

macro_rules! float {
    ($t:ty) => {{
        bounded!($t);
        type T = $t;
        const DOWN: T = T::ONE.next_down();
        const UP: T = T::ONE.next_up();
        const NEG_ZERO: T = T::ZERO.next_toward(T::ZERO.with_sign(true));
        const END: T = T::MAX.next_up();
        const INVALID: T = T::SNAN.next_down();
        assert_eq!(DOWN.to_bits(), T::ONE.next_down_by(1)?.to_bits());
        assert_eq!(UP.to_bits(), T::ONE.next_up_by(1)?.to_bits());
        assert!(NEG_ZERO.is_sign_negative() && NEG_ZERO.is_zero());
        assert_eq!(NEG_ZERO.total_cmp(&T::ZERO), Ordering::Less);
        assert_eq!(END, T::INFINITY);
        assert!(INVALID.is_nan() && !INVALID.is_signaling());
        assert_eq!(T::ZERO.next_up(), T::MIN_POSITIVE_SUBNORMAL);
        assert_eq!(T::INFINITY.next_down(), T::MAX);
        let fine = "1.00".parse::<T>()?;
        assert_eq!(fine.next_toward(T::ONE).to_bits(), fine.to_bits());
        let ordered = [
            T::NAN.with_sign(true),
            T::SNAN.with_sign(true),
            T::NEG_INFINITY,
            T::MIN,
            T::ONE.with_sign(true),
            fine.with_sign(true),
            NEG_ZERO,
            T::ZERO,
            T::MIN_POSITIVE_SUBNORMAL,
            fine,
            T::ONE,
            UP,
            T::MAX,
            T::INFINITY,
            T::SNAN,
            T::NAN,
        ];
        for (i, x) in ordered.iter().enumerate() {
            for (j, y) in ordered.iter().enumerate() {
                assert_eq!(x.total_cmp(y), i.cmp(&j));
                if let Some(ord) = x.partial_cmp(y) {
                    let expected = match ord {
                        Ordering::Less => x.next_up(),
                        Ordering::Greater => x.next_down(),
                        Ordering::Equal => x.with_sign(y.is_sign_negative()),
                    };
                    assert_eq!(x.next_toward(*y).to_bits(), expected.to_bits());
                }
            }
        }
    }};
}

#[test]
fn ieee_order() -> Result<(), Box<dyn std::error::Error>> {
    float!(Bid32);
    float!(Bid64);
    float!(Bid96);
    float!(Bid128);
    float!(Bid256);
    float!(Dpd32);
    float!(Dpd64);
    float!(Dpd96);
    float!(Dpd128);
    float!(Dpd256);
    Ok(())
}
