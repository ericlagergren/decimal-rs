//! Compare once-rounded weighted means with independent exact products.
use core::{fmt::Debug, str::FromStr};

use numkit::{
    Bid32, Bid64, Bid128, Compact64, ConversionError, DecimalMath, DotNetDecimal, Dpd32, Dpd64,
    Dpd128, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, InterchangeContext, Rounding, Scaled96,
    Scaled128, Scaled256, Status,
};
type Result = core::result::Result<(), Box<dyn std::error::Error>>;
type Checked<T> = core::result::Result<T, ConversionError>;

fn common<T: DecimalMath + Debug + FromStr<Err: std::error::Error + 'static>>() -> Result {
    let xs = ["10".parse::<T>()?, "30".parse()?];
    let w = ["3".parse::<T>()?, "1".parse()?];
    assert_eq!(T::try_weighted_mean_exact(&xs, &w)?, "15".parse()?);
    assert_eq!(
        T::try_weighted_mean(&xs, &["-3".parse()?, "1".parse()?])?,
        "0".parse()?
    );
    assert_eq!(
        T::try_weighted_mean(&xs, &["1".parse()?, "-1".parse()?]),
        Err(ConversionError::DivisionByZero)
    );
    assert_eq!(
        T::try_weighted_mean(&xs, &["0".parse()?, "0".parse()?]),
        Err(ConversionError::DivisionByZero)
    );
    assert_eq!(
        T::try_weighted_mean(&xs, &[]),
        Err(ConversionError::Invalid)
    );
    assert_eq!(
        T::try_weighted_mean(&[], &[]),
        Err(ConversionError::Invalid)
    );
    assert_eq!(
        T::try_weighted_mean_exact(&xs, &["1".parse()?, "2".parse()?]),
        Err(ConversionError::Inexact)
    );
    Ok(())
}
#[test]
fn parity() -> Result {
    macro_rules! check {
        ($($t:ty),+) => { $({
            const X:$t=<$t>::MAX;
            const A:Checked<$t>=<$t>::weighted_mean(&[X,X],&[X,X]);
            const E:Checked<$t>=<$t>::weighted_mean_exact(&[X,X,X],&[X,X,X]);
            const R:Checked<($t,Status)>=<$t>::weighted_mean_round(&[X],&[X],Rounding::Floor);
            assert_eq!(A?,X);
            assert_eq!(E?,X);
            assert_eq!(R?.0,X);
            common::<$t>()?;
        })+ };
    }
    check!(
        Bid32,
        Bid64,
        numkit::Bid96,numkit::Bid256,numkit::Dpd96,numkit::Dpd256,numkit::Numeric<5,2>,
        Bid128,
        Dpd32,
        Dpd64,
        Dpd128,
        Fixed32<2>,
        Fixed64<2>,
        Fixed96<2>,
        Fixed128<2>,
        Fixed256<2>,
        Compact64,
        Scaled96,
        Scaled128,
        Scaled256,
        DotNetDecimal
    );
    #[cfg(feature = "alloc")]
    common::<numkit::Decimal>()?;
    Ok(())
}
#[test]
fn sparse_ties_and_signs() -> Result {
    let a = Scaled256::from_i128(1, i32::MIN);
    let b = Scaled256::from_i128(1, i32::MAX);
    let c = Scaled256::from_i128(-1, i32::MIN);
    let x = Scaled256::from_i128(17, 0);
    assert_eq!(Scaled256::weighted_mean_exact(&[x, x], &[a, b])?, x);
    assert_eq!(Scaled256::weighted_mean_exact(&[x, x, b], &[a, c, b])?, b);
    let xs = [Bid64::ONE, "1.000000000000001".parse()?, Bid64::ONE];
    let w = [Bid64::ONE, Bid64::ONE, Bid64::MIN_POSITIVE_SUBNORMAL];
    let mut cx = InterchangeContext::new(Rounding::HalfUp);
    assert_eq!(cx.weighted_mean(&xs, &w)?, Bid64::ONE);
    assert!(cx.status().contains(Status::INEXACT));
    let above = [xs[0], xs[1], xs[1]];
    assert_eq!(Bid64::weighted_mean(&above, &w)?, xs[1]);
    assert_eq!(
        Bid64::weighted_mean(&[Bid64::INFINITY], &[Bid64::ZERO]),
        Err(ConversionError::NonFinite)
    );
    Ok(())
}
#[test]
fn final_round_only() -> Result {
    type F = Fixed64<2>;
    let one = F::from_raw(1);
    let two = F::from_raw(2);
    assert_eq!(F::weighted_mean(&[one, two], &[one, one])?, two);
    assert_eq!(
        F::weighted_mean_round(&[one, two], &[one, one], Rounding::Down)?.0,
        one
    );
    assert_eq!(
        F::weighted_mean(&[F::MAX, F::MIN], &[two, F::from_raw(-1)]),
        Err(ConversionError::Range)
    );
    Ok(())
}
#[cfg(feature = "alloc")]
#[test]
fn differential() -> Result {
    use numkit::{Context, Decimal};
    let mut seed = 65u128;
    for _ in 0..96 {
        let mut make = || {
            core::array::from_fn::<_, 5, _>(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let x = Dpd64::from_bits(seed as u64);
                if x.is_finite() { x } else { Dpd64::ONE }
            })
        };
        let xs = make();
        let weights = make();
        let mut exact = Context::UNLIMITED;
        let mut n = Decimal::ZERO;
        let mut d = Decimal::ZERO;
        for (x, w) in xs.iter().zip(weights) {
            let term = exact.mul(x, &w);
            n = exact.add(&n, &term);
            d = exact.add(&d, &w);
        }
        for mode in [
            Rounding::HalfEven,
            Rounding::HalfUp,
            Rounding::HalfDown,
            Rounding::HalfCeiling,
            Rounding::HalfFloor,
            Rounding::Up,
            Rounding::Down,
            Rounding::Floor,
            Rounding::Ceiling,
            Rounding::ZeroFiveUp,
        ] {
            let mut cx = Context::DECIMAL64.with_rounding(mode);
            let reference = cx.div(&n, &d);
            let (z, status) = Dpd64::weighted_mean_round(&xs, &weights, mode)?;
            assert_eq!(z.to_decimal(), reference);
            assert_eq!(
                status.contains(Status::INEXACT),
                cx.status().contains(Status::INEXACT)
            );
        }
    }
    Ok(())
}

#[test]
fn terminating_quotient_keeps_preferred_exponent() -> Result {
    for s in ["1.00", "100", "3.200", "-100.0"] {
        let x = s.parse::<Dpd64>()?;
        let (z, flags) = Dpd64::weighted_mean_round(&[x], &[Dpd64::ONE], Rounding::HalfEven)?;
        assert_eq!(z, x);
        assert_eq!(z.exponent(), x.exponent());
        assert!(flags.is_empty());
    }
    Ok(())
}
