//! Exact quotients, sign conventions, and independently representable outputs.
use core::{fmt::Debug, str::FromStr};

use decimal::{
    Bid32, Bid64, Bid128, Compact64, ConversionError, DecimalDivRem, DecimalMath, DotNetDecimal,
    Dpd32, Dpd64, Dpd128, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Scaled96, Scaled128,
    Scaled256,
};

type Result = core::result::Result<(), Box<dyn std::error::Error>>;

fn signs<T: DecimalMath + Debug + FromStr<Err: std::error::Error + 'static>>() -> Result {
    let a = "-10.25".parse::<T>()?;
    for (n, t, e) in [("3", "-3", "-4"), ("-3", "3", "4")] {
        let b = n.parse::<T>()?;
        assert_eq!(a.try_div_rem(&b)?, (t.parse()?, "-1.25".parse()?));
        assert_eq!(a.try_div_rem_euclid(&b)?, (e.parse()?, "1.75".parse()?));
        assert_eq!(a.try_div_euclid(&b)?, e.parse()?);
        assert_eq!(a.try_div_int(&b)?, t.parse()?);
        assert_eq!(
            a.try_div_floor(&b)?,
            if n == "3" { e.parse()? } else { t.parse()? }
        );
        assert_eq!(
            a.try_div_ceil(&b)?,
            if n == "3" { t.parse()? } else { e.parse()? }
        );
        assert_eq!(a.try_rem_near(&b)?, "-1.25".parse()?);
        assert!(!a.try_is_multiple_of(&b)?);
        assert!(b.try_is_multiple_of(&b)?);
    }
    assert_eq!(
        a.try_div_rem(&"0".parse()?),
        Err(ConversionError::DivisionByZero)
    );
    Ok(())
}

#[test]
fn all_formats() -> Result {
    signs::<Bid32>()?;
    signs::<Bid64>()?;
    signs::<Bid128>()?;
    signs::<Dpd32>()?;
    signs::<Dpd64>()?;
    signs::<Dpd128>()?;
    signs::<Fixed32<2>>()?;
    signs::<Fixed64<2>>()?;
    signs::<Fixed96<2>>()?;
    signs::<Fixed128<2>>()?;
    signs::<Fixed256<2>>()?;
    signs::<Compact64>()?;
    signs::<Scaled96>()?;
    signs::<Scaled128>()?;
    signs::<Scaled256>()?;
    signs::<DotNetDecimal>()?;
    #[cfg(feature = "alloc")]
    signs::<decimal::Decimal>()?;
    Ok(())
}

#[test]
fn exhaustive_small_integers() -> Result {
    type F = Fixed32<0>;
    for a in -128i32..=127 {
        for b in -16i32..=16 {
            if b == 0 {
                continue;
            }
            let (x, y) = (F::from_raw(a), F::from_raw(b));
            let (q, r) = x.try_div_rem(&y)?;
            assert_eq!((q.raw(), r.raw()), (a / b, a % b));
            let (q, r) = x.try_div_rem_euclid(&y)?;
            assert_eq!((q.raw(), r.raw()), (a.div_euclid(b), a.rem_euclid(b)));
            let near = (f64::from(a) / f64::from(b)).round_ties_even() as i32;
            assert_eq!(x.try_rem_near(&y)?.raw(), a - near * b);
            assert_eq!(
                x.try_div_floor(&y)?.raw(),
                (f64::from(a) / f64::from(b)).floor() as i32
            );
            assert_eq!(
                x.try_div_ceil(&y)?.raw(),
                (f64::from(a) / f64::from(b)).ceil() as i32
            );
        }
    }
    Ok(())
}

#[test]
fn const_and_range() -> Result {
    type F = Fixed256<0>;
    const MINUS_ONE: F = F::from_i128(-1);
    const R: core::result::Result<F, ConversionError> = F::MIN.checked_rem_euclid(MINUS_ONE);
    assert_eq!(R?, F::ZERO);
    assert_eq!(F::MIN.try_div_rem(&MINUS_ONE), Err(ConversionError::Range));
    type Tens = Fixed32<-1>;
    let x = Tens::from_raw(11);
    let y = Tens::from_raw(2);
    assert_eq!(x.try_div_rem(&y), Err(ConversionError::Inexact));
    assert_eq!(x.try_rem_euclid(&y)?.raw(), 1);
    const BAD: core::result::Result<Bid64, ConversionError> =
        Bid64::ONE.checked_div_int(Bid64::NAN);
    assert_eq!(BAD, Err(ConversionError::NonFinite));
    const W: core::result::Result<(Dpd32, Dpd32), ConversionError> =
        Dpd32::ONE.checked_div_rem(Dpd32::ONE);
    assert_eq!(W?, (Dpd32::ONE, Dpd32::ZERO));
    Ok(())
}

#[test]
fn extreme_scales() -> Result {
    let a = Scaled256::from_i128(1, i32::MIN);
    let b = Scaled256::from_i128(7, i32::MAX);
    // 10 has order six modulo 7 and (2^32-1) mod 6 = 3.
    assert_eq!(a.try_rem_near(&b)?, Scaled256::from_i128(-1, i32::MAX));
    assert_eq!(a.try_rem_euclid(&b)?, Scaled256::from_i128(6, i32::MAX));
    assert_eq!(a.try_div_rem(&b), Err(ConversionError::Range));
    let tiny = Scaled256::from_i128(-1, i32::MAX);
    assert_eq!(tiny.try_rem_euclid(&a), Err(ConversionError::Inexact));
    assert_eq!(tiny.try_div_floor(&a)?, Scaled256::from_i128(-1, 0));
    let huge = Bid128::MAX;
    assert!(huge.try_is_multiple_of(&Bid128::MIN_POSITIVE_SUBNORMAL)?);
    assert_eq!(huge.try_div_int(&Bid128::ONE), Err(ConversionError::Range));
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn wide_against_big_integers() -> Result {
    use decimal::{Context, Decimal};
    let mut seed = 1777u64;
    let mut sample = || {
        let words = core::array::from_fn(|_| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
            seed
        });
        Scaled256::new(words, (seed % 501) as i32 - 250)
    };
    for _ in 0..256 {
        let (a, b) = (sample(), sample());
        let (x, y) = (Decimal::from(a), Decimal::from(b));
        let mut cx = Context::UNLIMITED;
        assert_eq!(Decimal::from(a.try_rem_near(&b)?), cx.rem_near(&x, &y));
        let (q, r) = cx.div_rem(&x, &y);
        if q.precision() <= 76 {
            let (got_q, got_r) = a.try_div_rem(&b)?;
            assert_eq!(Decimal::from(got_q), q);
            assert_eq!(Decimal::from(got_r), r);
        } else if q.precision() > 77 {
            assert_eq!(a.try_div_int(&b), Err(ConversionError::Range));
        }
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn remainder_survives_quotient_overflow() -> Result {
    use decimal::{Context, Decimal, Status};

    // 10^6 is 1 modulo 7. The exponent is 5 modulo 6, so the
    // residue is 5, even though the quotient is far too large.
    let a: Decimal = "1e4294967297".parse()?;
    let b = Decimal::from(7);
    assert_eq!(a.checked_div_int(&b), Err(ConversionError::Range));
    assert_eq!(a.checked_div_rem(&b), Err(ConversionError::Range));
    assert_eq!(a.checked_rem_euclid(&b)?, Decimal::from(5));
    assert_eq!((-&a).checked_rem_euclid(&-&b)?, Decimal::from(2));
    assert_eq!(a.checked_rem_near(&-&b)?, Decimal::from(-2));
    assert_eq!((-&a).checked_rem_near(&b)?, Decimal::from(2));
    assert!(!a.checked_is_multiple_of(&b)?);
    let z = (-&a).checked_rem_near(&"2.00".parse()?)?;
    assert!(z.is_zero() && z.is_sign_negative());
    assert_eq!(z.exponent(), -2);
    assert!(a.checked_is_multiple_of(&Decimal::from(8))?);

    // Context arithmetic still requires a representable quotient.
    let mut cx = Context::UNLIMITED;
    assert!(cx.rem_near(&a, &b).is_nan());
    assert!(cx.status().contains(Status::DIVISION_IMPOSSIBLE));
    Ok(())
}
