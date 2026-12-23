//! Digit positions, exact scale fit, parity and special values.
use core::{fmt::Debug, str::FromStr};

use decimal::{
    Bid32, Bid64, Bid128, Compact64, DecimalMath, Digits, DotNetDecimal, Dpd32, Dpd64, Dpd128,
    Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Scaled96, Scaled128, Scaled256,
};

type Result = core::result::Result<(), Box<dyn std::error::Error>>;

fn queries<T: DecimalMath + Debug + FromStr<Err: std::error::Error + 'static>>() -> Result {
    let x = "-12.300".parse::<T>()?;
    assert_eq!(x.digits().collect::<Vec<_>>(), [1, 2, 3, 0, 0]);
    let mut it = x.digits();
    assert_eq!(it.next_back(), Some(0));
    assert_eq!(it.next(), Some(1));
    assert_eq!(it.len(), 3);
    assert_eq!(it.rev().collect::<Vec<_>>(), [0, 3, 2]);
    assert_eq!(
        (
            x.coefficient_digits(),
            x.significant_digits(),
            x.trailing_zeros()
        ),
        (5, 3, 2)
    );
    assert_eq!((x.integer_digits(), x.fractional_digits()), (2, 3));
    assert_eq!(x.digit_at(i64::MAX), Some(0));
    assert_eq!(x.digit_at(i64::MIN), Some(0));
    assert_eq!(x.digit_at(-1), Some(3));
    assert!(x.fits_precision_scale(3, 1));
    assert!(!x.fits_precision_scale(2, 1));
    assert!(!x.fits_precision_scale(3, 0));
    assert!(!x.is_odd() && !x.is_even());
    assert!("10.000".parse::<T>()?.is_power_of_ten());
    assert!(!"-10.000".parse::<T>()?.is_power_of_ten());
    assert!("0.010".parse::<T>()?.is_power_of_ten());
    assert!("-3.000".parse::<T>()?.is_odd());
    assert!("12.000".parse::<T>()?.is_even());
    let zero = "0.000".parse::<T>()?;
    assert!(zero.is_even() && !zero.is_power_of_ten());
    assert_eq!(zero.significant_digits(), 1);
    assert!(zero.fits_precision_scale(1, i64::MIN));
    assert!(!zero.fits_precision_scale(0, 0));
    Ok(())
}

#[test]
fn parity() -> Result {
    macro_rules! check {
        ($($t:ty),+) => { $({
            const Z: $t = <$t>::ZERO;
            const D: Digits = Z.digits();
            const A: (usize,u64,u64,usize,usize,Option<u8>,bool,bool,bool,bool) = (
                Z.coefficient_digits(),Z.integer_digits(),Z.fractional_digits(),
                Z.significant_digits(),Z.trailing_zeros(),Z.digit_at(0),
                Z.is_power_of_ten(),Z.is_even(),Z.is_odd(),Z.fits_precision_scale(1,0));
            assert_eq!(D.collect::<Vec<_>>(), [0]);
            assert_eq!(A,(1,1,Z.fractional_digits(),1,0,Some(0),false,true,false,true));
            queries::<$t>()?;
        })+ };
    }
    check!(
        Bid32,
        Bid64,
        Bid128,
        Dpd32,
        Dpd64,
        Dpd128,
        Fixed32<3>,
        Fixed64<3>,
        Fixed96<3>,
        Fixed128<3>,
        Fixed256<3>,
        Scaled96,
        Scaled128,
        Scaled256,
        Compact64,
        DotNetDecimal
    );
    #[cfg(feature = "alloc")]
    queries::<decimal::Decimal>()?;
    Ok(())
}

#[test]
fn extremes() {
    for x in [Bid64::INFINITY, Bid64::NAN] {
        assert_eq!(x.digits().len(), 0);
        assert_eq!(x.digit_at(0), None);
        assert!(!x.fits_precision_scale(1, 0) && !x.is_odd() && !x.is_even());
    }
    let x = Scaled128::new(12, i32::MIN);
    assert_eq!(x.integer_digits(), 2147483650);
    assert!(x.fits_precision_scale(2, i32::MIN as i64));
    assert!(!x.fits_precision_scale(2, i64::MAX));
    assert!(!x.fits_precision_scale(2, i64::MIN));
    let y = Scaled128::new(1, i32::MAX);
    assert_eq!(y.fractional_digits(), i32::MAX as u64);
    assert!(!y.is_odd() && !y.is_even());
    assert!(Fixed32::<-2>::from_raw(12).fits_precision_scale(2, -2));
    assert_eq!(
        Fixed256::<0>::MIN
            .digits()
            .map(|n| char::from(b'0' + n))
            .collect::<String>(),
        "57896044618658097711785492504343953926634992332820282019728792003956564819968"
    );
}

#[test]
fn differential_fit() {
    for raw in -300..=300 {
        let x = Fixed32::<2>::from_raw(raw);
        for s in -2..=5 {
            let n = i64::from(raw) * 10i64.pow((s + 2) as u32);
            for p in 1..=6 {
                assert_eq!(
                    x.fits_precision_scale(p, s),
                    n % 10000 == 0 && (n / 10000).abs() < 10i64.pow(p as u32)
                );
            }
        }
    }
}
#[cfg(feature = "alloc")]
#[test]
fn multiple_blocks() -> Result {
    let s = format!("123{}", "0".repeat(71));
    let x = s.parse::<Scaled256>()?;
    let y = s.parse::<decimal::Decimal>()?;
    assert!(x.digits().eq(y.digits()));
    assert_eq!(x.trailing_zeros(), 71);
    assert_eq!(y.trailing_zeros(), 71);
    assert_eq!(y.digit_at(72), Some(2));
    Ok(())
}
