//! Compact word layout and checked arithmetic at both scale boundaries.
use decimal::{
    Compact64 as D, ConversionError as Error, DecimalConvert,
    Rounding::{Ceiling, HalfEven},
    Scaled96,
};
#[test]
fn endpoints() -> Result<(), Error> {
    assert_eq!(size_of::<D>(), 8);
    let limit = 1i128 << 55;
    assert_eq!(D::new(-limit, -128)?, D::MIN);
    assert_eq!(D::new(limit - 1, -128)?, D::MAX);
    assert_eq!(D::new(limit, 0), Err(Error::Range));
    assert_eq!(D::new(-limit - 1, 0), Err(Error::Range));
    assert_eq!(D::MIN.checked_neg(), Err(Error::Range));
    assert_eq!(D::new(0, -129), Err(Error::Range));
    assert_eq!(D::new(0, 128), Err(Error::Range));
    for scale in -128..=127 {
        for c in [-limit, -10, 0, 5, limit - 1] {
            let x = D::new(c, scale)?;
            let y = D::from_bits(x.to_bits());
            assert_eq!((y.raw(), y.scale()), (c, scale));
            assert_eq!(x.to_string().parse::<D>()?.to_bits(), x.to_bits());
            assert_eq!(
                D::try_from_exact(&Scaled96::try_from_exact(&x)?)?.to_bits(),
                x.to_bits()
            );
        }
    }
    Ok(())
}
#[test]
fn preferred_scale_and_rounding() -> Result<(), Error> {
    let a = D::new(1, 127)?;
    let b = D::new(5, 1)?;
    assert_eq!(a.checked_mul_exact(b), Err(Error::Inexact));
    assert_eq!(
        a.checked_mul(b, HalfEven)?.to_bits(),
        D::new(0, 127)?.to_bits()
    );
    assert_eq!(a.checked_mul(b, Ceiling)?, a);
    assert_eq!(a.rescale(128, HalfEven), Err(Error::Range));
    assert_eq!(
        D::MAX.checked_mul(D::new(10, 0)?, HalfEven),
        Err(Error::Range)
    );
    assert_eq!("1E129".parse::<D>()?.to_bits(), D::new(10, -128)?.to_bits());
    assert_eq!("10E-128".parse::<D>()?, a);
    assert_eq!(
        D::new(1, 0)?
            .checked_div(D::new(3, 0)?, HalfEven)?
            .to_string(),
        "0.33333333333333333"
    );
    assert_eq!(
        D::new(2, 0)?
            .checked_div(D::new(3, 0)?, HalfEven)?
            .to_string(),
        "0.6666666666666667"
    );
    assert_eq!(D::new(123, 2)?.checked_rem(D::new(1, 0)?)?, D::new(23, 2)?);
    Ok(())
}
