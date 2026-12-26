//! Compile each concrete operation in a mandatory constant context.
use core::cmp::Ordering;

use numkit::{
    Bid32, Bid64, Bid128, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64, Dpd128, Fixed32,
    Fixed64, Fixed96, Fixed128, Fixed256, Rounding, Scaled96, Scaled128, Scaled256, Status,
};

macro_rules! words {
    ($t:ty) => {{
        const X: $t = <$t>::MAX;
        const ONE: $t = <$t>::ONE;
        const ZERO: $t = <$t>::ZERO;
        const SUM: $t = ONE.const_mul_add_mul(ONE, ZERO, X);
        const DIFF: $t = X.const_mul_sub_mul(X, X, X);
        const NEG: ($t, Status) = X.const_mul_sub_mul_round(X, X, X, Rounding::Floor);
        const BAD: ($t, Status) =
            ZERO.const_mul_add_mul_round(<$t>::INFINITY, X, ONE, Rounding::Up);
        const ORDER: Option<Ordering> = X.const_cmp_products(X, X, ONE);
        assert_eq!(SUM, ONE);
        assert_eq!(DIFF, ZERO);
        assert!(NEG.0.is_sign_negative() && NEG.0.is_zero());
        assert_eq!(NEG.1, Status::CLAMPED);
        assert!(BAD.0.is_nan());
        assert_eq!(BAD.1, Status::INVALID_OPERATION);
        assert_eq!(ORDER, Some(Ordering::Greater));
    }};
}

#[test]
fn words() {
    words!(Bid32);
    words!(Bid64);
    words!(Bid128);
    words!(Dpd32);
    words!(Dpd64);
    words!(Dpd128);
}

macro_rules! fixed {
    ($t:ty) => {{
        const M: $t = <$t>::MIN;
        const CANCEL: Result<$t, ConversionError> = M.checked_mul_sub_mul(M, M, M, Rounding::Floor);
        const ADD: Result<$t, ConversionError> = M.checked_mul_add_mul(M, M, M, Rounding::HalfEven);
        const COMPARE: Option<Ordering> = M.const_cmp_products(M, M, M);
        assert_eq!(CANCEL?, <$t>::ZERO);
        assert_eq!(ADD, Err(ConversionError::Range));
        assert_eq!(COMPARE, Some(Ordering::Equal));
    }};
}

#[test]
fn fixed() -> Result<(), ConversionError> {
    fixed!(Fixed32<0>);
    fixed!(Fixed64<0>);
    fixed!(Fixed96<0>);
    fixed!(Fixed128<0>);
    fixed!(Fixed256<0>);
    fixed!(Scaled96);
    fixed!(Compact64);
    fixed!(Scaled128);
    fixed!(Scaled256);
    fixed!(DotNetDecimal);
    type Cents = Fixed64<2>;
    const X: Cents = Cents::from_raw(5);
    const Y: Cents = Cents::from_raw(10);
    const CENT: Result<Cents, ConversionError> = X.checked_mul_add_mul(Y, X, Y, Rounding::HalfEven);
    assert_eq!(CENT?.raw(), 1);
    Ok(())
}

#[test]
fn full_width_alignment() -> Result<(), ConversionError> {
    const X: Scaled256 = Scaled256::new(Fixed256::<0>::MAX.raw(), 76);
    const Y: Scaled256 = Scaled256::from_i128(1, 300);
    const Z: Result<Scaled256, ConversionError> = X.checked_mul_sub_mul(X, Y, Y, Rounding::Down);
    assert_eq!(Z?, X.checked_mul(X, Rounding::Down)?);
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn compare_wide_products_to_unbounded() {
    use numkit::Decimal;
    let mut seed = 989u64;
    let mut sample = || {
        let words = core::array::from_fn(|_| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            seed
        });
        Scaled256::new(words, (seed % 501) as i32 - 250)
    };
    for _ in 0..256 {
        let [a, b, c, d] = core::array::from_fn(|_| sample());
        let x = Decimal::from(a) * Decimal::from(b);
        let y = Decimal::from(c) * Decimal::from(d);
        assert_eq!(a.const_cmp_products(b, c, d), x.partial_cmp(&y));
        for r in [
            Rounding::HalfEven,
            Rounding::HalfUp,
            Rounding::HalfDown,
            Rounding::HalfCeiling,
            Rounding::HalfFloor,
            Rounding::Up,
            Rounding::Down,
            Rounding::Ceiling,
            Rounding::Floor,
            Rounding::ZeroFiveUp,
        ] {
            let parts = |z: Scaled256| (z.raw(), z.scale());
            for (got, exact) in [
                (a.checked_mul_add_mul(b, c, d, r), &x + &y),
                (a.checked_mul_sub_mul(b, c, d, r), &x - &y),
            ] {
                assert_eq!(
                    got.map(parts),
                    Scaled256::round_from(&exact, r).map(parts),
                    "{r:?} {exact}"
                );
            }
        }
    }
}
