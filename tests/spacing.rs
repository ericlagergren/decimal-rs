//! Dense cohorts, grid crossings, sign changes and exact endpoint distances.
use core::{fmt::Debug, str::FromStr};

use decimal::{
    Bid32, Bid64, Bid128, Compact64, ConversionError, DecimalMath, DotNetDecimal, Dpd32, Dpd64,
    Dpd128, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Scaled96, Scaled128, Scaled256, Ulps,
};
type Result = core::result::Result<(), Box<dyn std::error::Error>>;
type Checked<T> = core::result::Result<T, ConversionError>;

fn grid<T: DecimalMath + Debug + FromStr<Err: std::error::Error + 'static>>() -> Result {
    let x = "1.00".parse::<T>()?;
    assert_eq!(x.try_quantum()?, "0.01".parse::<T>()?);
    let z = "0".parse::<T>()?;
    let y = "-1.00".parse::<T>()?;
    let r = y.try_ulp_distance(&x)?;
    assert_eq!(x.try_next_down_by_wide(r)?, y);
    assert_eq!(y.try_next_up_by_wide(r)?, x);
    assert_eq!(x.try_next_down_by(0)?.exponent(), x.exponent());
    assert_eq!(x.try_next_up_by(4)?.try_ulp_distance(&x)?, Ulps::from(4));
    assert_eq!(z.try_ulp()?, z.try_spacing_up()?);
    assert_eq!(z.try_ulp()?, z.try_spacing_down()?);
    assert_eq!(z.try_next_up_by(1)?, z.try_ulp()?);
    assert_eq!(z.try_next_down_by(1)?.try_next_up_by(2)?, z.try_ulp()?);
    Ok(())
}

#[test]
fn parity() -> Result {
    macro_rules! check {
        ($($t:ty),+) => { $({
            const MIN:$t = <$t>::MIN;
            const MAX:$t = <$t>::MAX;
            const R:Checked<Ulps> = MIN.ulp_distance(&MAX);
            const UP:Checked<$t> = MIN.next_up_by(1);
            const DOWN:Checked<$t> = MAX.next_down_by(1);
            const Q:Checked<$t> = MAX.quantum();
            const U:Checked<$t> = MAX.ulp();
            const A:Checked<$t> = MAX.spacing_down();
            const B:Checked<$t> = MIN.spacing_up();
            assert_eq!(MIN.next_up_by_wide(R?)?,MAX);
            assert_eq!(MAX.next_down_by_wide(R?)?,MIN);
            assert_eq!(UP?.next_down_by(1)?,MIN);
            assert_eq!(DOWN?.next_up_by(1)?,MAX);
            assert_eq!(Q?,U?);
            assert_eq!(A?,B?);
            assert_eq!(MIN.spacing_down(),Err(ConversionError::Range));
            assert_eq!(MAX.spacing_up(),Err(ConversionError::Range));
            assert_eq!(MAX.next_up_by(1),Err(ConversionError::Range));
            assert_eq!(MIN.next_down_by(1),Err(ConversionError::Range));
            assert_eq!(MAX.next_up_by_wide(Ulps::MAX),Err(ConversionError::Range));
            grid::<$t>()?;
        })+ };
    }
    check!(
        Bid32,
        Bid64,
        decimal::Bid96,
        Bid128,
        decimal::Bid256,
        Dpd32,
        Dpd64,
        decimal::Dpd96,
        Dpd128,
        decimal::Dpd256,
        decimal::Numeric<5, 2>,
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
    grid::<decimal::Decimal>()?;
    Ok(())
}

#[test]
fn powers_and_boundaries() -> Result {
    let x = "1.00".parse::<Bid64>()?;
    assert_eq!(x.ulp_distance(&Bid64::ONE)?, Ulps::ZERO);
    assert_eq!(x.ulp()?, "1e-15".parse::<Bid64>()?);
    assert_eq!(x.spacing_down()?, "1e-16".parse::<Bid64>()?);
    assert_eq!(x.spacing_up()?, x.ulp()?);
    assert_eq!((-x).spacing_up()?, x.spacing_down()?);
    assert_eq!((-x).spacing_down()?, x.spacing_up()?);
    assert_eq!(
        Bid64::MIN_POSITIVE.spacing_down()?,
        Bid64::MIN_POSITIVE_SUBNORMAL
    );
    let z = Bid64::MIN_POSITIVE_SUBNORMAL
        .with_sign(true)
        .next_up_by(1)?;
    assert!(z.is_zero() && z.is_sign_negative());
    assert_eq!(z.ulp_distance(&Bid64::ZERO)?, Ulps::ZERO);
    assert_eq!(
        Bid64::INFINITY.next_down_by(1),
        Err(ConversionError::NonFinite)
    );
    assert_eq!(Dpd32::NAN.ulp(), Err(ConversionError::NonFinite));
    assert_eq!(Fixed32::<-3>::ZERO.ulp()?.raw(), 1);
    assert_eq!(Fixed32::<-3>::from_raw(1).next_down_by(3)?.raw(), -2);
    assert_eq!(
        Fixed256::<0>::MIN.ulp_distance(&Fixed256::<0>::MAX)?,
        (Ulps::ONE << 256usize) - Ulps::ONE
    );
    assert!(Scaled256::MIN.ulp_distance(&Scaled256::MAX)?.bit_len() > 256);
    Ok(())
}

#[test]
fn irregular_boundaries() -> Result {
    for m in [i128::MAX, i128::MIN] {
        let x = Scaled128::new(m, 0);
        let y = Scaled128::new(m / 10 + m.signum(), -1);
        let expected = Scaled128::new(10 - (m % 10).abs(), 0);
        assert_eq!(x.ulp_distance(&y)?, Ulps::ONE);
        let (a, b) = if m > 0 { (x, y) } else { (y, x) };
        assert_eq!(a.next_up_by(1)?, b);
        assert_eq!(b.next_down_by(1)?, a);
        assert_eq!(a.spacing_up()?, expected);
        assert_eq!(b.spacing_down()?, expected);
    }
    let m = DotNetDecimal::MAX_COEFFICIENT;
    let x = DotNetDecimal::new(false, m, 1)?;
    assert_eq!(x.spacing_up()?, DotNetDecimal::new(false, 5, 1)?);
    assert_eq!(x.next_up_by(1)?, DotNetDecimal::new(false, m / 10 + 1, 0)?);
    Ok(())
}

#[test]
fn repeated_neighbors() -> Result {
    let mut seed = 739u128;
    macro_rules! compare {
        ($($t:ty),+) => { $({
            for _ in 0..256 {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                let x = <$t>::from_bits(seed as _);
                if !x.is_finite() { continue; }
                let mut up = x;
                let mut down = x;
                for _ in 0..17 {
                    up = up.next_up();
                    down = down.next_down();
                }
                if up.is_finite() {
                    assert_eq!(x.next_up_by(17)?,up);
                    assert_eq!(x.ulp_distance(&up)?,Ulps::from(17));
                    assert_eq!(x.spacing_up()?,x.next_up()-x);
                }
                if down.is_finite() {
                    assert_eq!(x.next_down_by(17)?,down);
                    assert_eq!(x.ulp_distance(&down)?,Ulps::from(17));
                    assert_eq!(x.spacing_down()?,x-x.next_down());
                }
            }
        })+ };
    }
    compare!(Bid32, Bid64, Bid128, Dpd32, Dpd64, Dpd128);
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn default_grid() -> Result {
    use decimal::{BigUint, Context, Decimal, DecimalFloat};
    let x = "1.00000000000000000000000".parse::<Decimal>()?;
    assert_eq!(x.next_up_by(1)?, x.next_up());
    let y = "1.00000000000000001".parse::<Decimal>()?;
    assert_eq!(y.ulp(), Err(ConversionError::Inexact));
    assert_eq!(y.quantum()?, Decimal::new(1, 17));
    let tiny = Decimal::from_parts(false, BigUint::from(1u8), Context::DEFAULT.etiny())?;
    assert_eq!(Decimal::ZERO.next_up_by(1)?, tiny);
    let high = Decimal::from_parts(false, BigUint::from(1u8), decimal::MAX_EXPONENT)?;
    let n = high.ulp_distance(&tiny)?;
    assert_eq!(tiny.next_up_by_wide(n)?, high);
    Ok(())
}
