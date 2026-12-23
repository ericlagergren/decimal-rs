//! Public trait contracts shared by algorithms with different bounds.

use core::{fmt::Debug, str::FromStr};

use decimal::{
    Bid32, Bid64, Bid128, ConversionError, DecimalArithmetic, DecimalClassify, DecimalExp,
    DecimalFixed, DecimalFloat, DecimalHyperbolic, DecimalInterchange, DecimalMath, DecimalRoots,
    DecimalRound, DecimalTrig, DotNetDecimal, Dpd32, Dpd64, Dpd128, Fixed32, Fixed64, Fixed96,
    Fixed128, Fixed256, Rounding, Scaled96, Scaled128, Status,
};

fn square<T: DecimalArithmetic>(x: &T) -> Result<T, ConversionError> {
    x.try_mul(x)
}

fn norm<T: DecimalRoots>(x: &T, y: &T, z: &T) -> Result<T, ConversionError> {
    x.try_hypot3(y, z)
}

fn neighbors<T: DecimalFloat>(x: &T) -> (T, T) {
    (x.next_down(), x.next_up())
}

fn common<T: DecimalMath + FromStr + Debug>()
where
    T::Err: Debug,
{
    let n = |s: &str| s.parse::<T>().unwrap();
    let (a, b, c) = (n("2"), n("3"), n("6"));
    let (zero, one) = (n("0"), n("1"));
    assert_eq!(
        T::try_from_rounded(&Bid32::ONE, Rounding::Down),
        Ok(one.clone())
    );
    assert_eq!(a.try_copy_sign(&n("-1")), Ok(n("-2")));
    assert_eq!(a.try_scaleb(-1, Rounding::HalfEven), Ok(n("0.2")));
    assert_eq!(square(&a), Ok(n("4")));
    assert_eq!(norm(&a, &b, &c), Ok(n("7")));
    assert_eq!(n("-8").try_cbrt(), Ok(n("-2")));
    assert_eq!(a.try_powi(-2), Ok(n("0.25")));
    assert_eq!(b.try_exp2(), Ok(n("8")));
    assert_eq!(n("8").try_log2(), Ok(b.clone()));
    assert_eq!(n("9").try_log(&b), Ok(a.clone()));
    assert_eq!(zero.try_ln_1p(), Ok(zero.clone()));
    assert_eq!(zero.try_exp_m1(), Ok(zero.clone()));
    assert_eq!(n("1.5").try_sin_pi(), Ok(n("-1")));
    assert_eq!(n("-0.5").try_cos_pi(), Ok(zero.clone()));
    assert_eq!(
        a.try_sin_cos(),
        Ok((a.try_sin().unwrap(), a.try_cos().unwrap()))
    );
    assert_eq!(zero.try_sinh(), Ok(zero.clone()));
    assert_eq!(zero.try_cosh(), Ok(one.clone()));
    assert_eq!(zero.try_tanh(), Ok(zero.clone()));
    assert_eq!(zero.try_asinh(), Ok(zero.clone()));
    assert_eq!(one.try_acosh(), Ok(zero.clone()));
    assert_eq!(zero.try_atanh(), Ok(zero.clone()));
    assert_eq!(n("-1.25").try_floor(), Ok(n("-2")));
    assert_eq!(n("-1.25").try_ceil(), Ok(n("-1")));
    assert_eq!(n("-1.25").try_trunc(), Ok(n("-1")));
    assert_eq!(n("1.25").try_quantize(1, Rounding::HalfEven), Ok(n("1.2")));
    assert_eq!(n("-1.25").try_quantize(1, Rounding::HalfUp), Ok(n("-1.3")));
    assert_eq!(n("25").try_quantize(-1, Rounding::HalfEven), Ok(n("20")));
    assert!(a.is_integer() && a.is_finite() && !a.is_zero());
    assert_eq!(a.adjusted(), 0);
    assert!(a.total_cmp(&b).is_lt());
    assert!(a.total_cmp_abs(&n("-2")).is_eq());
}

#[test]
fn shared_contract() {
    common::<Bid32>();
    common::<Bid64>();
    common::<Bid128>();
    common::<Dpd32>();
    common::<Dpd64>();
    common::<Dpd128>();
    common::<Fixed32<3>>();
    common::<Scaled96>();
    common::<Scaled128>();
    common::<Fixed64<4>>();
    common::<Fixed96<6>>();
    common::<Fixed128<18>>();
    common::<Fixed256<60>>();
    common::<DotNetDecimal>();
    common::<decimal::Bid96>();
    common::<decimal::Bid256>();
    common::<decimal::Dpd96>();
    common::<decimal::Dpd256>();
    common::<decimal::Scaled256>();
    common::<decimal::Compact64>();
    common::<decimal::Numeric<12, 4>>();
    #[cfg(feature = "alloc")]
    common::<decimal::Decimal>();
}

fn rounded<T: DecimalInterchange>(x: T, y: T) -> (T, Status) {
    x.div_round(y, Rounding::Down)
}

#[test]
fn ieee_boundaries() {
    macro_rules! check {
        ($t:ty) => {{
            let one = <$t>::ONE;
            let zero = <$t>::ZERO;
            let (lo, hi) = neighbors(&one);
            assert_eq!(hi - one, <$t>::EPSILON);
            assert_eq!(lo.next_up(), one);
            assert_eq!(hi.next_down(), one);
            assert_eq!(zero.next_down(), -<$t>::MIN_POSITIVE_SUBNORMAL);
            assert_eq!(zero.next_toward(-zero).to_bits(), (-zero).to_bits());
            assert_eq!(<$t>::MAX.next_up(), <$t>::INFINITY);
            assert_eq!(<$t>::MIN.next_down(), <$t>::NEG_INFINITY);
            assert_eq!(<$t>::MIN_POSITIVE.next_down().next_up(), <$t>::MIN_POSITIVE);
            assert!(
                <$t>::MIN_POSITIVE_SUBNORMAL.try_ln_1p().unwrap() == <$t>::MIN_POSITIVE_SUBNORMAL
            );
            assert_eq!(
                rounded(one, zero),
                (<$t>::INFINITY, Status::DIVISION_BY_ZERO)
            );
            assert_eq!(
                <$t>::SNAN.sqrt_round(Rounding::Up).1,
                Status::INVALID_OPERATION
            );
            assert_eq!(
                zero.rem_round(zero, Rounding::Down).1,
                Status::DIVISION_UNDEFINED | Status::INVALID_OPERATION
            );
            assert_eq!(
                one.quantize_round(i64::MIN, Rounding::HalfEven).1,
                Status::INVALID_OPERATION
            );
            assert!(DecimalClassify::same_quantum(&one, &zero));
            assert!(!one.same_quantum(&"1.00".parse().unwrap()));
            assert!(one.try_log(&one).unwrap().is_nan());
            assert_eq!(one.try_atanh(), Ok(<$t>::INFINITY));
            let z = "-0e10".parse::<$t>().unwrap();
            assert_eq!(z.try_tanh().unwrap().to_bits(), z.to_bits());
            assert_eq!(<$t>::INFINITY.try_tanh(), Ok(one));
            assert!(<$t>::INFINITY.try_atanh().unwrap().is_nan());
            assert_eq!(<$t>::INFINITY.try_acosh(), Ok(<$t>::INFINITY));
            assert_eq!(one.try_powi(i32::MIN), Ok(one));
            assert_eq!(<$t>::MAX.try_cos_pi(), Ok(one));
            assert_eq!(<$t>::MAX.try_sin_pi(), Ok(zero));
            assert!(<$t>::SNAN.try_asinh().unwrap().is_nan());
            assert_eq!((-zero).try_sin_pi().unwrap().to_bits(), (-zero).to_bits());
        }};
    }
    check!(Bid32);
    check!(Bid64);
    check!(Bid128);
    check!(Dpd32);
    check!(Dpd64);
    check!(Dpd128);
}

#[test]
fn integer_conversions_and_formatting() {
    assert_eq!(Bid32::try_from(12_345_678), Err(ConversionError::Inexact));
    assert_eq!(i128::try_from(Fixed128::<0>::MIN), Ok(i128::MIN));
    assert_eq!(Fixed128::<0>::try_from(i128::MIN), Ok(Fixed128::<0>::MIN));
    assert_eq!(
        Fixed128::<0>::try_from(u128::MAX),
        Err(ConversionError::Range)
    );
    assert_eq!(
        i16::try_from(Bid32::INFINITY),
        Err(ConversionError::NonFinite)
    );
    assert_eq!(u8::try_from(-Dpd64::ZERO), Ok(0));
    assert_eq!(u8::try_from(-Dpd64::ONE), Err(ConversionError::Range));
    assert_eq!(
        u128::try_from("1.01".parse::<Dpd64>().unwrap()),
        Err(ConversionError::Inexact)
    );
    assert_eq!(
        u64::try_from(Bid128::try_from(u64::MAX).unwrap()),
        Ok(u64::MAX)
    );
    assert_eq!(
        format!("{:.2e}", "9.995".parse::<Bid64>().unwrap()),
        "1.00e1"
    );
    assert_eq!(format!("{:+011.2E}", Dpd64::ONE), "+00001.00E0");
    assert_eq!(format!("{:E}", Fixed64::<2>::from_raw(1200)), "1.200E1");
    assert_eq!(
        format!("{:.3e}", Fixed96::<255>::from_raw(1).unwrap()),
        "1.000e-255"
    );
    assert_eq!(format!("{:e}", -DotNetDecimal::ZERO), "-0e0");
    assert_eq!(format!("{:e}", Bid64::NEG_INFINITY), "-Infinity");
}

#[test]
fn fixed_limits() {
    type T = Fixed64<2>;
    assert_eq!(T::MAX.try_ceil(), Err(ConversionError::Range));
    assert_eq!(T::MIN.try_floor(), Err(ConversionError::Range));
    assert_eq!(
        T::MAX.try_quantize(i64::MIN, Rounding::Up),
        Err(ConversionError::Range)
    );
    assert_eq!(T::MAX.try_quantize(i64::MIN, Rounding::Down), Ok(T::ZERO));
    let a = T::from_raw(200);
    assert_eq!(a.try_sqrt_round(Rounding::Up), Ok(T::from_raw(142)));
    assert_eq!(a.try_sqrt_round(Rounding::Down), Ok(T::from_raw(141)));
    let tiny = DotNetDecimal::new(false, 1, 28).unwrap();
    let half = DotNetDecimal::new(false, 5, 1).unwrap();
    assert_eq!(tiny.try_mul_round(&half, Rounding::Up), Ok(tiny));
    assert_eq!(
        tiny.try_mul_round(&half, Rounding::HalfEven),
        Ok(DotNetDecimal::ZERO)
    );
    let mut set = std::collections::HashSet::new();
    set.insert(DotNetDecimal::ONE);
    set.insert(DotNetDecimal::ZERO);
    assert!(set.contains(&"1.00".parse().unwrap()));
    assert!(set.contains(&"-0.00".parse().unwrap()));
}

#[cfg(feature = "alloc")]
#[test]
fn exact_operators() {
    use decimal::{Context, Decimal};
    let n = |s: &str| s.parse::<Decimal>().unwrap();
    let x = n("9999999999999999999999999999999999999999");
    assert_eq!(&x + &x, n("19999999999999999999999999999999999999998"));
    assert_eq!(
        &x * Decimal::from(10),
        n("99999999999999999999999999999999999999990")
    );
    assert_eq!(&x % Decimal::from(7), Decimal::from(3));
    assert_eq!(Decimal::ONE / Decimal::from(3), n("0.3333333333333333"));
    let mut ctx = Context::new(7).unwrap().with_rounding(Rounding::Ceiling);
    assert_eq!(ctx.exp_m1(&n("1e-100")), n("1.000001e-100"));
    ctx.rounding = Rounding::Floor;
    assert_eq!(ctx.ln_1p(&n("1e-100")), n("9.999999e-101"));
    assert_eq!(ctx.tanh(&n("1e100")), n("0.9999999"));
}

#[cfg(feature = "num-traits")]
#[test]
fn identities() {
    use num_traits::{Bounded, MulAdd, One, Zero};
    assert_eq!(<Bid64 as One>::one(), Bid64::ONE);
    assert_eq!(<Dpd64 as Zero>::zero(), Dpd64::ZERO);
    assert_eq!(<Fixed96<3> as Bounded>::min_value(), Fixed96::MIN);
    assert_eq!(
        MulAdd::mul_add(Bid32::ONE, Bid32::ONE, Bid32::ONE),
        Bid32::try_from(2).unwrap()
    );
}

#[cfg(feature = "serde")]
#[test]
fn deserialize_fixed() {
    use serde::{
        Serialize,
        de::{
            DeserializeOwned,
            value::{Error, StrDeserializer},
        },
    };

    fn parse<T: DeserializeOwned + Serialize>(s: &str) -> Result<T, Error> {
        T::deserialize(StrDeserializer::new(s))
    }

    assert_eq!(parse::<Fixed64<2>>("12.34").unwrap().raw(), 1234);
    assert_eq!(parse::<Fixed96<2>>("12.34").unwrap().raw(), 1234);
    assert_eq!(parse::<Fixed128<2>>("12.34").unwrap().raw(), 1234);
    assert!(parse::<Fixed64<2>>("12.345").is_err());
    assert!(parse::<Fixed96<2>>("12.345").is_err());
    assert!(parse::<Fixed128<2>>("12.345").is_err());
    assert_eq!(
        parse::<DotNetDecimal>("12.345").unwrap().to_string(),
        "12.345"
    );
}

#[cfg(feature = "alloc")]
#[test]
fn rounding_near_midpoints() {
    use decimal::{Context, Decimal};

    let n = |s: &str| s.parse::<Decimal>().unwrap();
    let mut c = Context::new(3).unwrap();
    // The first correction crosses the midpoint even though x is tiny.
    assert_eq!(c.exp_m1(&n("1.2449999999999e-12")), n("1.25e-12"));
    assert_eq!(c.ln_1p(&n("1.2450000000001e-12")), n("1.24e-12"));
    assert_eq!(c.sinh(&n("1.2449999999999999999999999e-12")), n("1.25e-12"));
    assert_eq!(c.tanh(&n("1.2450000000000000000000001e-12")), n("1.24e-12"));
    let mut c = Context::new(34).unwrap();
    assert_eq!(
        c.cos_pi(&n("1e-10")),
        n("0.9999999999999999999506519779945532")
    );
}

#[test]
fn runtime_scale_limits() {
    let large = Scaled128::new(1, i32::MIN);
    assert_eq!(large.try_sin_cos(), Err(ConversionError::Range));
    assert_eq!(large.try_floor(), Ok(large));
    assert_eq!(
        large.try_quantize(i64::MAX, Rounding::HalfEven),
        Err(ConversionError::Range)
    );
    let b = Scaled128::new(10i128.pow(38) + 1, 38);
    assert_eq!(large.try_log(&b).unwrap().adjusted(), 47);
    let tiny = Scaled96::new(1, i32::MAX).unwrap();
    assert_eq!(tiny.try_exp_m1(), Ok(tiny));
    assert_eq!(tiny.try_ceil(), Scaled96::new(1, 0));
    assert_eq!(
        Fixed32::<-3>::from_raw(15).try_quantize(-4, Rounding::HalfEven),
        Ok(Fixed32::from_raw(20))
    );
}

#[test]
fn wide_rounding() {
    type T = Fixed256<0>;
    assert_eq!(
        u128::try_from(T::try_from(u128::MAX).unwrap()),
        Ok(u128::MAX)
    );
    assert_eq!(i128::try_from(T::MIN), Err(ConversionError::Range));
    assert_eq!(format!("{:.3e}", T::MAX), "5.790e76");
    assert_eq!(
        T::MAX.try_hypot3(&T::MIN, &T::MIN),
        Err(ConversionError::Range)
    );
    let x = "1e-60".parse::<Fixed256<130>>().unwrap();
    assert_eq!(
        x.try_exp_m1().unwrap().try_sub(&x).unwrap().raw(),
        [5000000000, 0, 0, 0]
    );
    assert_eq!(
        x.try_sub(&x.try_ln_1p().unwrap()).unwrap().raw(),
        [5000000000, 0, 0, 0]
    );
    assert_eq!(
        "51".parse::<Fixed256<50>>().unwrap().try_sinh().unwrap(),
        "704674541213469398224607165618508439434238035955448619710278895587209926e-50"
            .parse()
            .unwrap()
    );
    assert_eq!(
        "51".parse::<Fixed256<50>>().unwrap().try_cosh().unwrap(),
        "704674541213469398224607165618508439434238043050922781994983034570479314e-50"
            .parse()
            .unwrap()
    );
}
