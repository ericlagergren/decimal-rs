//! Regular fraction expansions, signed endpoints and a brute-force oracle.
use core::{fmt::Debug, str::FromStr};

use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalMath, DotNetDecimal,
    Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric,
    Scaled96, Scaled128, Scaled256,
};

type Int = Fixed256<0>;
type Result = core::result::Result<(), Box<dyn std::error::Error>>;

const fn pair(p: i128, q: i128) -> (Int, Int) {
    (Int::from_i128(p), Int::from_i128(q))
}

fn parity<T: DecimalMath + FromStr<Err: std::error::Error + 'static>>() -> Result
where
    T::Ratio: Debug + PartialEq,
{
    let x = "-1.250".parse::<T>()?;
    assert_eq!(x.try_continued_fraction()?.count(), 3);
    assert_eq!(x.try_convergents()?.last(), Some(x.try_to_ratio()?));
    assert_eq!(x.try_limit_denominator(4)?, x.try_to_ratio()?);
    Ok(())
}

#[test]
fn all_formats() -> Result {
    macro_rules! cases { ($($t:ty),*)=>{$(parity::<$t>()?;)*}; }
    cases!(Bid32,Bid64,Bid96,Bid128,Bid256,Dpd32,Dpd64,Dpd96,Dpd128,Dpd256,
        Fixed32<2>,Fixed64<2>,Fixed96<2>,Fixed128<2>,Fixed256<2>,Numeric<9,2>,
        Compact64,Scaled96,Scaled128,Scaled256,DotNetDecimal);
    #[cfg(feature = "alloc")]
    parity::<decimal::Decimal>()?;
    Ok(())
}

#[test]
fn signed_and_const() -> Result {
    const X: Fixed64<2> = Fixed64::from_raw(-125);
    const BEST: core::result::Result<(Int, Int), ConversionError> = X.limit_denominator(3);
    const FIRST: Option<Int> = match X.continued_fraction() {
        Ok(mut x) => x.next_term(),
        Err(_) => None,
    };
    const RATIO: Option<(Int, Int)> = match X.convergents() {
        Ok(mut x) => x.next_ratio(),
        Err(_) => None,
    };
    assert_eq!(BEST?, pair(-4, 3));
    assert_eq!(FIRST, Some(Int::from_i128(-2)));
    assert_eq!(RATIO, Some(pair(-2, 1)));
    let mut it = X.convergents()?;
    assert_eq!(it.next(), RATIO);
    assert_eq!(it.next(), Some(pair(-1, 1)));
    assert_eq!(it.next(), Some(pair(-5, 4)));
    assert_eq!(it.next(), None);
    assert_eq!(it.next(), None);
    for x in [Int::MIN, Int::ZERO, Int::MAX] {
        assert!(x.continued_fraction()?.eq([x]));
        assert!(x.convergents()?.eq([(x, Int::from_i128(1))]));
    }
    assert!(
        "-0.00"
            .parse::<Bid64>()?
            .continued_fraction()?
            .eq([Int::ZERO])
    );
    Ok(())
}

#[test]
fn intermediate_and_extreme() -> Result {
    let pi = "3.141592653589793".parse::<Dpd64>()?;
    assert!(
        pi.continued_fraction()?
            .take(5)
            .eq([3, 7, 15, 1, 292].map(Int::from_i128))
    );
    assert_eq!(pi.limit_denominator(100)?, pair(311, 99));
    assert_eq!(pi.limit_denominator(113)?, pair(355, 113));
    assert_eq!(pi.limit_denominator(0), Err(ConversionError::Invalid));
    for x in [Bid64::INFINITY, Bid64::NAN, "sNaN".parse()?] {
        assert_eq!(
            x.continued_fraction().err(),
            Some(ConversionError::NonFinite)
        );
        assert_eq!(x.limit_denominator(1), Err(ConversionError::NonFinite));
    }
    let tiny = Scaled128::new(-1, i32::MAX);
    assert_eq!(tiny.convergents().err(), Some(ConversionError::Range));
    assert_eq!(tiny.limit_denominator(u64::MAX)?, pair(0, 1));
    for x in [
        Fixed256::<75>::MIN,
        Fixed256::<75>::MAX,
        Fixed256::<75>::from_i128(-1),
    ] {
        assert_eq!(x.convergents()?.last(), Some(x.to_ratio()?));
    }
    let x = "0.00000000000000000003".parse::<Bid128>()?;
    assert_eq!(x.limit_denominator(u64::MAX)?, pair(1, u64::MAX as i128));
    Ok(())
}

/// Compare the two closest numerators at every possible denominator.
/// Visit denominators in increasing order and retain the first exact tie.
fn oracle(n: i128, max: u64) -> (i128, i128) {
    let (mut p, mut q, mut err) = (0, 1, 101);
    for d in 1..=i128::from(max) {
        let a = (n * d).div_euclid(100);
        for b in [a, a + 1] {
            let e = (n * d - 100 * b).abs();
            if e * q < err * d {
                (p, q, err) = (b, d, e);
            }
        }
    }
    (p, q)
}

#[test]
fn exhaustive_hundredths() -> Result {
    for n in -200..=200 {
        let x = Fixed128::<2>::from_raw(n);
        for max in 1..=32 {
            let (p, q) = oracle(n, max);
            assert_eq!(x.limit_denominator(max)?, pair(p, q), "{n}/100, cap {max}");
            #[cfg(feature = "alloc")]
            {
                let y = x.to_string().parse::<decimal::Decimal>()?;
                assert_eq!(
                    y.limit_denominator(max)?,
                    (p.into(), q.unsigned_abs().into())
                );
            }
        }
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn beyond_four_limbs() -> Result {
    use decimal::{BigInt, Decimal};
    let x = "1e-200".parse::<Decimal>()?;
    let (p, q) = x.to_ratio()?;
    assert!(
        x.continued_fraction()?
            .eq([BigInt::ZERO, BigInt::from(q.clone())])
    );
    assert_eq!(x.convergents()?.last(), Some((p, q)));
    let y = "-1e200".parse::<Decimal>()?;
    assert_eq!(y.limit_denominator(1)?, y.to_ratio()?);
    Ok(())
}

#[test]
fn direct_ratio() -> Result {
    use decimal::ContinuedFraction;
    let (n, d) = pair(710, 226);
    let mut x = ContinuedFraction::from_ratio(n, d)?;
    assert!(x.clone().eq([3, 7, 16].map(Int::from_i128)));
    assert_eq!(x.clone().convergents().last(), Some(pair(355, 113)));
    assert_eq!(x.clone().limit_denominator(100)?, pair(311, 99));
    assert_eq!(x.next(), Some(Int::from_i128(3)));
    assert_eq!(x.clone().convergents().last(), Some(pair(113, 16)));
    assert_eq!(x.by_ref().count(), 2);
    assert_eq!(x.limit_denominator(1), Err(ConversionError::Invalid));
    assert_eq!(
        ContinuedFraction::from_ratio(n, Int::ZERO).err(),
        Some(ConversionError::DivisionByZero)
    );
    assert_eq!(
        ContinuedFraction::from_ratio(n, Int::MIN).err(),
        Some(ConversionError::Invalid)
    );
    let x = ContinuedFraction::from_ratio(Int::MIN, Int::MAX)?;
    assert_eq!(x.convergents().last(), Some((Int::MIN, Int::MAX)));
    Ok(())
}
