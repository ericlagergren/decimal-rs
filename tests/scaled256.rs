//! Regression tests for large coefficients, cancellation and extreme scales.
use core::hash::{Hash, Hasher};
use std::collections::hash_map::DefaultHasher;

use decimal::{
    ConversionError as Error, DecimalConvert, DecimalRoots, Fixed256, Rounding::HalfEven,
    Scaled128, Scaled256 as D,
};

fn hash(x: D) -> u64 {
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

#[test]
fn widening_and_endpoints() -> Result<(), Error> {
    let a = Scaled128::new(i128::MIN, -7);
    let b = Scaled128::new(i128::MIN, 5);
    let p = a.checked_widening_mul(b)?;
    assert_eq!(p.raw(), [0, 0, 0, 1 << 62]);
    assert_eq!(p.scale(), -2);
    assert_eq!(
        p.checked_div_exact(D::try_from_exact(&a)?)?,
        D::try_from_exact(&b)?
    );
    assert_eq!(Scaled128::MAX.checked_widening_mul(a), Err(Error::Range));
    assert_eq!(
        Scaled128::new(0, i32::MAX).checked_widening_mul(b),
        Err(Error::Range)
    );
    for x in [D::MIN, D::MAX, D::from_i128(-17, i32::MAX)] {
        let y = x.to_string().parse::<D>()?;
        assert_eq!((x.raw(), x.scale()), (y.raw(), y.scale()));
        assert_eq!(x.checked_sub(x)?, D::ZERO);
    }
    assert_eq!(D::MIN.checked_neg(), Err(Error::Range));
    assert_eq!(D::MAX.checked_add(D::MAX), Err(Error::Range));
    assert_eq!(
        D::from_i128(1, 0).checked_div(D::ZERO, HalfEven),
        Err(Error::DivisionByZero)
    );
    Ok(())
}

#[test]
fn single_rounding() -> Result<(), Error> {
    let u = D::from_i128(1, 0);
    let p = D::from_i128(1, -76);
    let a = p.checked_add(u)?;
    let b = p.checked_sub(u)?;
    let c = D::from_i128(-1, -152);
    assert_eq!(a.checked_mul_add(b, c, HalfEven)?, u.checked_neg()?);
    assert_eq!(a.checked_mul(b, HalfEven)?.checked_add(c)?, D::ZERO);
    let q = u.checked_div(D::from_i128(3, 0), HalfEven)?;
    assert_eq!(q.to_string(), format!("0.{}", "3".repeat(77)));
    assert_eq!(u.checked_div_exact(D::from_i128(3, 0)), Err(Error::Inexact));
    assert_eq!(
        u.checked_div_to(D::from_i128(8, 0), 2, HalfEven)?,
        D::from_i128(12, 2)
    );
    let large = D::from_i128(1, i32::MIN);
    let small = D::from_i128(3, i32::MAX);
    assert_eq!(large.checked_rem(small)?, D::from_i128(1, i32::MAX));
    assert_eq!(large.checked_div_to(small, 1, HalfEven), Err(Error::Range));
    let tiny = small.checked_div_to(large, -1, decimal::Rounding::Up)?;
    assert_eq!((tiny.raw(), tiny.scale()), ([1, 0, 0, 0], -1));
    Ok(())
}

#[test]
fn mixed_quantum() -> Result<(), Error> {
    let a = D::from_i128(-3, 0);
    let b = D::from_i128(-300, 2);
    assert_eq!(hash(a), hash(b));
    assert_eq!(a, b);
    assert!(a < D::from_i128(-29, 1));
    assert_eq!(a.try_hypot(&D::from_i128(40, 1))?, D::from_i128(5, 0));
    assert_eq!(
        a.try_hypot3(&D::from_i128(40, 1), &D::from_i128(1200, 2))?,
        D::from_i128(13, 0)
    );
    let x = Fixed256::<5>::MIN;
    let y = D::try_from_exact(&x)?;
    assert_eq!(Fixed256::<5>::try_from_exact(&y)?, x);
    assert_eq!(D::try_from_exact(&D::MAX)?, D::MAX);
    #[cfg(feature = "alloc")]
    assert_eq!(D::try_from(&decimal::Decimal::from(y))?, y);
    Ok(())
}

#[test]
fn dense_storage_preserves_each_word() {
    const X: D = D::new([1, 2, 3, u64::MAX], i32::MAX);
    const NEG: Result<D, Error> = X.checked_neg();
    assert_eq!(size_of::<[D; 3]>(), 108);
    assert_eq!(NEG.map(D::raw), Ok([u64::MAX, !2, !3, 0]));
    assert_eq!(NEG.map(D::scale), Ok(i32::MAX));
    assert_eq!(
        format!("{X:?}"),
        format!(
            "Scaled256 {{ coefficient: {:?}, scale: {} }}",
            Fixed256::<0>::from_raw(X.raw()),
            i32::MAX
        )
    );
    for bit in 0..256 {
        let mut words = [0; 4];
        words[bit / 64] = 1 << (bit % 64);
        let x = D::new(words, i32::MIN);
        assert_eq!(x.raw(), words);
        assert_eq!(x.scale(), i32::MIN);
        assert_eq!(x.is_sign_negative(), bit == 255);
    }
}
