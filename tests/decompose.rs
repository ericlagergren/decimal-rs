//! Exact decomposition across signed endpoints and exponent limits.
use core::{fmt::Debug, str::FromStr};

use decimal::{
    Bid32, Bid64, Bid128, Compact64, ConversionError, DecimalClassify, DecimalMath, DotNetDecimal,
    Dpd32, Dpd64, Dpd128, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Scaled96, Scaled128,
    Scaled256,
};
type Result = core::result::Result<(), Box<dyn std::error::Error>>;

fn check<T: DecimalMath + Debug + FromStr<Err: std::error::Error + 'static>>() -> Result {
    let x = "-12.50".parse::<T>()?;
    let (i, f) = x.try_split()?;
    assert_eq!(i, "-12".parse::<T>()?);
    assert_eq!(f, "-0.50".parse::<T>()?);
    assert_eq!(i.exponent(), x.exponent());
    assert_eq!(f.exponent(), x.exponent());
    assert_eq!(x.try_fract()?, f);
    assert_eq!(x.try_significand()?, "-1.25".parse::<T>()?);
    assert_eq!(x.try_reduce()?, x);
    assert!(x.try_to_ratio().is_ok());
    Ok(())
}
#[test]
fn parity() -> Result {
    macro_rules! check_all {
        ($($t:ty),+) => { $({
            const Z:$t = <$t>::ZERO;
            const PAIR:core::result::Result<($t,$t),ConversionError> = Z.split();
            const F:core::result::Result<$t,ConversionError> = Z.fract();
            const S:core::result::Result<$t,ConversionError> = Z.significand();
            const R:core::result::Result<$t,ConversionError> = Z.reduce();
            const Q:core::result::Result<(Fixed256<0>,Fixed256<0>),ConversionError> = Z.to_ratio();
            assert_eq!(PAIR?, (F?,Z));
            assert_eq!(R?,S?);
            assert_eq!(Q?, (Fixed256::ZERO,Fixed256::from_i128(1)));
            check::<$t>()?;
        })+ };
    }
    check_all!(
        Bid32,
        Bid64,
        Bid128,
        Dpd32,
        Dpd64,
        Dpd128,
        Fixed32<2>,
        Fixed64<2>,
        Fixed96<2>,
        Fixed128<2>,
        Fixed256<2>,
        Scaled96,
        Scaled128,
        Scaled256,
        Compact64,
        DotNetDecimal
    );
    #[cfg(feature = "alloc")]
    check::<decimal::Decimal>()?;
    Ok(())
}
#[test]
fn special_and_signed_zero() -> Result {
    for s in ["-0.00", "-1.00", "-0.05", "-1E+88"] {
        let x = s.parse::<Dpd32>()?;
        let (i, f) = x.split()?;
        assert!(i.is_sign_negative() && f.is_sign_negative());
        assert!(i.same_quantum(&x) && f.same_quantum(&x));
        assert_eq!(i + f, x);
    }
    assert_eq!("-0.00".parse::<Bid32>()?.reduce()?.exponent(), 0);
    assert_eq!("1.2000".parse::<Dpd64>()?.reduce()?.exponent(), -1);
    assert_eq!("100E+90".parse::<Bid32>()?.reduce()?.exponent(), 90);
    assert_eq!(DotNetDecimal::new(true, 12000, 2)?.reduce()?.scale(), 0);
    for x in [Bid64::NAN, Bid64::INFINITY, "sNaN123".parse()?] {
        assert_eq!(x.split(), Err(ConversionError::NonFinite));
        assert_eq!(x.to_ratio(), Err(ConversionError::NonFinite));
        assert_eq!(x.significand(), Err(ConversionError::NonFinite));
        assert_eq!(x.reduce(), Err(ConversionError::NonFinite));
    }
    Ok(())
}

#[test]
fn exact_limits() -> Result {
    type Z = Fixed256<0>;
    assert_eq!(
        Fixed64::<2>::from_raw(-125).to_ratio()?,
        (Z::from_i128(-5), Z::from_i128(4))
    );
    assert_eq!(Z::MIN.to_ratio()?, (Z::MIN, Z::from_i128(1)));
    assert_eq!(
        Scaled128::new(1, i32::MAX).to_ratio(),
        Err(ConversionError::Range)
    );
    assert_eq!(Scaled128::new(10, i32::MIN).reduce()?.scale(), i32::MIN);
    assert_eq!(Scaled128::new(1, i32::MIN).fract()?.coefficient(), 0);
    assert_eq!(
        Fixed32::<0>::from_raw(12).significand(),
        Err(ConversionError::Inexact)
    );
    assert_eq!(
        Fixed32::<-2>::MIN.split()?,
        (Fixed32::<-2>::MIN, Fixed32::<-2>::ZERO)
    );
    assert_eq!(
        Fixed256::<32767>::MIN.split()?,
        (Fixed256::<32767>::ZERO, Fixed256::<32767>::MIN)
    );
    let large = Scaled256::new(Z::MIN.raw(), 77);
    assert_eq!(
        large.to_ratio()?.1,
        "661744490042422139897126953655970282852649688720703125".parse::<Z>()?
    );
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn differential() -> Result {
    use decimal::Decimal;
    let mut n = 73u64;
    for scale in 0..=76 {
        for _ in 0..4 {
            let words = core::array::from_fn(|_| {
                n = n.wrapping_mul(6364136223846793005).wrapping_add(1);
                n
            });
            let v = Scaled256::new(words, scale);
            let d = v.to_string().parse::<Decimal>()?;
            let (a, b) = v.split()?;
            let (i, f) = d.split()?;
            assert_eq!(a.to_string().parse::<Decimal>()?, i);
            assert_eq!(b.to_string().parse::<Decimal>()?, f);
            let (q, r) = v.to_ratio()?;
            let (m, k) = d.to_ratio()?;
            assert_eq!(q.to_string(), m.to_string());
            assert_eq!(r.to_string(), k.to_string());
        }
    }
    Ok(())
}
