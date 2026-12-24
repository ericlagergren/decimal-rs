//! Exact arithmetic, component boundaries and const evaluation.
use decimal::{ConversionError, Rational64, Rational128};

#[test]
fn endpoints() -> Result<(), ConversionError> {
    const X: Result<Rational64, ConversionError> =
        Rational64::from_integer(i64::MIN).checked_sub(Rational64::from_integer(i64::MIN));
    assert_eq!(X?, Rational64::ZERO);
    macro_rules! check {
        ($r:ident,$i:ty,$u:ty) => {{
            let min = $r::from_integer(<$i>::MIN);
            let max = $r::from_integer(<$i>::MAX);
            assert_eq!(min.checked_div(min)?, $r::ONE);
            assert_eq!(
                min.checked_div($r::from_integer(-1)),
                Err(ConversionError::Range)
            );
            assert_eq!(min.checked_add(max)?, $r::from_integer(-1));
            assert_eq!(max.checked_add($r::ONE), Err(ConversionError::Range));
            assert_eq!($r::new(0, <$u>::MAX)?, $r::ZERO);
            assert_eq!($r::new(0, 0), Err(ConversionError::DivisionByZero));
            assert_eq!(
                min.checked_div($r::ZERO),
                Err(ConversionError::DivisionByZero)
            );
            let h = $r::new(<$i>::MAX, 2)?;
            assert_eq!(h.checked_add(h)?, max);
            let x = $r::new(<$i>::MAX, <$u>::MAX)?;
            assert_eq!(x.checked_div(x)?, $r::ONE);
            assert!(x < h);
            assert_eq!(x.checked_recip(), Err(ConversionError::Range));
            let a = $r::new(<$i>::MAX, <$i>::MAX as $u - 1)?;
            assert_eq!(a.checked_mul(a.checked_recip()?)?, $r::ONE);
            assert_eq!(x.checked_mul(x), Err(ConversionError::Range));
        }};
    }
    check!(Rational64, i64, u64);
    check!(Rational128, i128, u128);
    Ok(())
}

#[test]
fn signed_grid() -> Result<(), ConversionError> {
    for a in -7..=7 {
        for b in 1..=6 {
            let x = Rational64::new(a, b)?;
            for c in -7..=7 {
                for d in 1..=6 {
                    let y = Rational64::new(c, d)?;
                    let t = a * d as i64;
                    let u = c * b as i64;
                    assert_eq!(x.cmp(&y), t.cmp(&u));
                    assert_eq!(x.checked_add(y)?, Rational64::new(t + u, b * d)?);
                    assert_eq!(x.checked_sub(y)?, Rational64::new(t - u, b * d)?);
                    assert_eq!(x.checked_mul(y)?, Rational64::new(a * c, b * d)?);
                    if c != 0 {
                        assert_eq!(
                            x.checked_div(y)?,
                            Rational64::new(t * c.signum(), u.unsigned_abs())?
                        );
                    }
                }
            }
        }
    }
    Ok(())
}
