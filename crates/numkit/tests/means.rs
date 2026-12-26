//! Exact accumulation and one final quotient.
use core::{fmt::Debug, str::FromStr};

use numkit::{
    Bid32, Bid64, Bid128, Compact64, ConversionError, DecimalMath, DotNetDecimal, Dpd32, Dpd64,
    Dpd128, ExactSum, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, InterchangeContext, Rounding,
    Scaled96, Scaled128, Scaled256, Status,
};
type Result = core::result::Result<(), Box<dyn std::error::Error>>;
type Checked<T> = core::result::Result<T, ConversionError>;

fn common<T: DecimalMath + Debug + FromStr<Err: std::error::Error + 'static>>() -> Result {
    let xs = ["1.00".parse::<T>()?, "0".parse()?, "0".parse()?];
    assert_eq!(T::try_mean_exact(&xs), Err(ConversionError::Inexact));
    let (n, s) = T::try_mean_round(&xs, Rounding::HalfEven)?;
    assert_eq!(n, T::try_mean(&xs)?);
    assert!(s.contains(Status::ROUNDED | Status::INEXACT));
    assert_eq!(T::try_mean(&[]), Err(ConversionError::Invalid));
    assert_eq!(
        T::try_mean_exact(&["1.00".parse()?, "-0.50".parse()?])?,
        "0.25".parse()?
    );
    Ok(())
}

#[test]
fn parity() -> Result {
    macro_rules! check {
        ($($t:ty),+) => { $({
            const X:$t=<$t>::MAX;
            const M:Checked<$t>=<$t>::mean(&[X,X]);
            const E:Checked<$t>=<$t>::mean_exact(&[X,X,X]);
            const R:Checked<($t,Status)>=<$t>::mean_round(&[X,X],Rounding::Ceiling);
            assert_eq!(M?,X);
            assert_eq!(E?,X);
            assert_eq!(R?.0,X);
            common::<$t>()?;
        })+ };
    }
    check!(
        Bid32,
        Bid64,
        numkit::Bid96,
        Bid128,
        numkit::Bid256,
        Dpd32,
        Dpd64,
        numkit::Dpd96,
        Dpd128,
        numkit::Dpd256,
        numkit::Numeric<5, 2>,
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
fn signs_and_ties() -> Result {
    type F = Fixed32<-2>;
    for (mode, pos, neg) in [
        (Rounding::HalfEven, 2, -2),
        (Rounding::HalfUp, 3, -3),
        (Rounding::HalfDown, 2, -2),
        (Rounding::HalfCeiling, 3, -2),
        (Rounding::HalfFloor, 2, -3),
        (Rounding::Down, 2, -2),
        (Rounding::Up, 3, -3),
        (Rounding::Floor, 2, -3),
        (Rounding::Ceiling, 3, -2),
        (Rounding::ZeroFiveUp, 2, -2),
    ] {
        for (sign, expected) in [(1, pos), (-1, neg)] {
            assert_eq!(
                F::mean_round(&[F::from_raw(2 * sign), F::from_raw(3 * sign)], mode)?
                    .0
                    .raw(),
                expected
            );
        }
    }
    let x = Bid64::ZERO.with_sign(true);
    assert!(Bid64::mean(&[x, x])?.is_sign_negative());
    assert!(
        Bid64::mean_round(&[x, Bid64::ZERO], Rounding::Floor)?
            .0
            .is_sign_negative()
    );
    assert_eq!(Bid64::mean(&[Bid64::NAN]), Err(ConversionError::NonFinite));
    let mut cx = InterchangeContext::default();
    let xs = [Bid64::ZERO, Bid64::MIN_POSITIVE_SUBNORMAL];
    assert!(cx.mean(&xs)?.is_zero());
    assert!(cx.status().contains(Status::UNDERFLOW | Status::INEXACT));
    Ok(())
}
#[test]
fn sparse_cancellation_and_merge() -> Result {
    let a = Scaled128::new(7, i32::MIN);
    let b = Scaled128::new(-7, i32::MIN);
    let c = Scaled128::new(3, i32::MAX);
    for xs in [[a, b, c], [c, a, b], [b, c, a]] {
        assert_eq!(Scaled128::mean_exact(&xs)?, Scaled128::new(1, i32::MAX));
    }
    let mut left = ExactSum::<Bid128>::new();
    let mut right = ExactSum::<Bid128>::new();
    assert_eq!(
        left.mean_round(Rounding::Down),
        Err(ConversionError::Invalid)
    );
    left.push(Bid128::MAX)?;
    right.push(Bid128::MIN)?;
    right.push("3".parse()?)?;
    left.merge(&right)?;
    assert_eq!(left.mean_round(Rounding::HalfEven)?.0, Bid128::ONE);
    let mut sum = ExactSum::<Fixed256<2>>::new();
    sum.push(Fixed256::MIN)?;
    for _ in 0..63 {
        sum.merge(&sum.clone())?;
    }
    assert_eq!(sum.mean_round(Rounding::HalfEven)?.0, Fixed256::MIN);
    Ok(())
}
#[cfg(feature = "alloc")]
#[test]
fn against_exact_integer_sum() -> Result {
    use numkit::{Context, Decimal};
    let mut state = 57u64;
    for _ in 0..128 {
        let xs: [Dpd64; 7] = core::array::from_fn(|_| {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let x = Dpd64::from_bits(state);
            if x.is_finite() { x } else { Dpd64::ZERO }
        });
        let mut exact = Context::UNLIMITED;
        let total = xs.iter().fold(Decimal::ZERO, |a, x| exact.add(&a, x));
        for mode in [
            Rounding::HalfEven,
            Rounding::Ceiling,
            Rounding::Floor,
            Rounding::ZeroFiveUp,
        ] {
            let mut cx = Context::DECIMAL64.with_rounding(mode);
            let reference = cx.div(&total, &Decimal::from(7));
            assert_eq!(Dpd64::mean_round(&xs, mode)?.0.to_decimal(), reference);
        }
    }
    Ok(())
}
