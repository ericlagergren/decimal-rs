//! Single-rounding and comparison cases for every representation.
use core::{cmp::Ordering, fmt::Debug, str::FromStr};

use numkit::{
    Bid32, Bid64, Bid128, Compact64, ConversionError, DecimalFused, DecimalMath, DotNetDecimal,
    Dpd32, Dpd64, Dpd128, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, InterchangeContext,
    Rounding, Scaled96, Scaled128, Scaled256, Status,
};

type Result = core::result::Result<(), Box<dyn std::error::Error>>;

fn parity<T: DecimalMath + Debug + FromStr<Err: std::error::Error + 'static>>() -> Result {
    let a = "0.25".parse::<T>()?;
    let b = "0.50".parse::<T>()?;
    assert_eq!(a.try_mul_add_mul(&b, &b, &a)?, a);
    assert_eq!(b.try_mul_sub_mul(&b, &b, &b)?, "0".parse::<T>()?);
    assert_eq!(a.cmp_products(&b, &b, &a), Some(Ordering::Equal));
    assert_eq!(a.cmp_products(&b, &b, &b), Some(Ordering::Less));
    Ok(())
}

#[test]
fn shared_api() -> Result {
    parity::<Bid32>()?;
    parity::<Bid64>()?;
    parity::<Bid128>()?;
    parity::<Dpd32>()?;
    parity::<Dpd64>()?;
    parity::<Dpd128>()?;
    parity::<Fixed32<2>>()?;
    parity::<Fixed64<2>>()?;
    parity::<Fixed96<2>>()?;
    parity::<Fixed128<2>>()?;
    parity::<Fixed256<2>>()?;
    parity::<DotNetDecimal>()?;
    parity::<Scaled96>()?;
    parity::<Compact64>()?;
    parity::<Scaled128>()?;
    parity::<Scaled256>()?;
    #[cfg(feature = "alloc")]
    parity::<numkit::Decimal>()?;
    Ok(())
}

#[test]
fn determinant_sign() -> Result {
    let a = "1.000000001".parse::<Bid64>()?;
    let b = "0.999999999".parse::<Dpd64>()?;
    let c = "1.000000002".parse::<Dpd64>()?;
    let d = "0.999999998".parse::<Bid64>()?;
    assert_eq!(a * b - c * d, Bid64::ZERO);
    assert!(a.mul_add(b, -(c * d)) < Bid64::ZERO);
    assert_eq!(a.cmp_products(&b, &c, &d), Some(Ordering::Greater));
    let (value, flags) = a.mul_sub_mul_round(b, c, d, Rounding::HalfEven);
    assert_eq!(value, "3e-18".parse()?);
    assert_eq!(flags, Status::EMPTY);
    assert_eq!(b.mul_sub_mul(a, c, d).to_bid_bits(), value.to_bits());
    Ok(())
}

#[test]
fn extreme_exponents_and_flags() {
    let x = Bid128::MAX;
    let y = Bid128::MIN_POSITIVE_SUBNORMAL;
    let one = Bid128::ONE;
    assert_eq!(x.cmp_products(&x, &x, &one), Some(Ordering::Greater));
    assert_eq!(
        y.cmp_products(&y, &Bid128::ZERO, &one),
        Some(Ordering::Greater)
    );
    let mut cx = InterchangeContext::new(Rounding::Floor);
    let z = cx.mul_sub_mul(x, x, x, x);
    assert!(z.is_zero() && z.is_sign_negative());
    assert_eq!(cx.status(), Status::CLAMPED);
    let (z, f) = one.mul_sub_mul_round(one, y, y, Rounding::Floor);
    assert_eq!(z, one.next_down());
    assert_eq!(f, Status::INEXACT | Status::ROUNDED);
    assert!(cx.mul_add_mul(y, y, y, y).is_zero());
    assert!(
        cx.status()
            .contains(Status::UNDERFLOW | Status::SUBNORMAL | Status::INEXACT)
    );
}

#[test]
fn specials() -> Result {
    let (inf, zero, x) = (Dpd32::INFINITY, Dpd32::ZERO, Dpd32::ONE);
    assert_eq!(inf.cmp_products(&x, &inf, &x), Some(Ordering::Equal));
    assert_eq!(inf.cmp_products(&zero, &x, &x), None);
    assert_eq!(x.cmp_products(&x, &Dpd32::NAN, &x), None);
    assert_eq!(x.mul_sub_mul(x, inf, x), -inf);
    for (z, f) in [
        inf.mul_sub_mul_round(x, inf, x, Rounding::Down),
        inf.mul_add_mul_round(zero, Dpd32::NAN, x, Rounding::Down),
    ] {
        assert!(z.is_nan());
        assert_eq!(f, Status::INVALID_OPERATION);
    }
    let (z, f) = Dpd32::NAN.mul_sub_mul_round(x, x, "-sNaN42".parse::<Dpd32>()?, Rounding::Down);
    assert_eq!(z.to_bits(), "-NaN42".parse::<Dpd32>()?.to_bits());
    assert_eq!(f, Status::INVALID_OPERATION);
    Ok(())
}

#[test]
fn fixed_extremes() -> Result {
    type F = Fixed256<0>;
    let m = F::MIN;
    assert_eq!(m.try_mul_sub_mul(&m, &m, &m)?, F::default());
    assert_eq!(m.try_mul_add_mul(&m, &m, &m), Err(ConversionError::Range));
    assert_eq!(
        m.cmp_products(&m, &F::MAX, &F::MAX),
        Some(Ordering::Greater)
    );
    // (-2^255)^2 - (2^255-1)^2 is positive but too large to narrow.
    assert_eq!(
        m.try_mul_sub_mul(&m, &F::MAX, &F::MAX),
        Err(ConversionError::Range)
    );
    let big = Scaled128::new(1, i32::MIN);
    let small = Scaled128::new(1, i32::MAX);
    assert_eq!(
        big.cmp_products(&big, &small, &small),
        Some(Ordering::Greater)
    );
    assert_eq!(big.try_mul_sub_mul(&big, &big, &big)?.raw(), 0);
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn rounded_against_exact_context() -> Result {
    use numkit::{Context, Decimal};
    let mut seed = 1381u64;
    let mut sample = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        Bid64::from_bits(seed)
    };
    for _ in 0..256 {
        let [a, b, c, d] = core::array::from_fn(|_| sample());
        if ![a, b, c, d].iter().all(|x| x.is_finite()) {
            continue;
        }
        let x = Decimal::from(a) * Decimal::from(b);
        let y = Decimal::from(c) * Decimal::from(d);
        assert_eq!(x.partial_cmp(&y), a.cmp_products(&b, &c, &d));
        for r in [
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
            let mut reference = Context::UNLIMITED.with_rounding(r);
            for (value, exact) in [
                (a.mul_add_mul_round(b, c, d, r), reference.add(&x, &y)),
                (a.mul_sub_mul_round(b, c, d, r), reference.sub(&x, &y)),
            ] {
                let mut cx = Context::DECIMAL64.with_rounding(r);
                let want = cx.round(&exact);
                assert_eq!(
                    Decimal::from(value.0).total_cmp(&want),
                    Ordering::Equal,
                    "{exact} {r:?}"
                );
                assert_eq!(value.1, cx.status(), "{exact} {r:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn different_product_scales() -> Result {
    let a = Scaled256::new(Fixed256::<0>::MAX.raw(), 75);
    let b = Scaled256::from_i128(1, 0);
    let tiny = Scaled256::from_i128(1, 500);
    let zero = Scaled256::ZERO;
    let exact = a.checked_mul(a, Rounding::HalfEven)?;
    assert_eq!(zero.try_mul_add_mul(&b, &a, &a)?, exact);
    assert_eq!(a.try_mul_add_mul(&a, &tiny, &b)?, exact);
    assert_eq!(b.cmp_products(&b, &a, &a), Some(Ordering::Less));
    let neg = a.checked_neg()?;
    assert_eq!(
        b.try_mul_sub_mul(&b, &a, &a)?,
        neg.checked_mul_add(a, b, Rounding::HalfEven)?
    );
    Ok(())
}
