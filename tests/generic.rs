//! Contracts shared by the decimal representations.

use core::{fmt::Debug, str::FromStr};

use decimal::{
    Context, ConversionError, Decimal, DecimalMath, DotNetDecimal, Dpd, Fixed64, Fixed96, Fixed128,
    Rounding, Status, d32, d64, d128,
};

fn arithmetic<T>()
where
    T: DecimalMath + FromStr + Debug,
    T::Err: Debug,
{
    let n = |s: &str| s.parse::<T>().unwrap();
    let (zero, one, two) = (n("0"), n("1"), n("2"));
    assert_eq!(T::try_from_exact(&d32::ONE), Ok(n("1")));
    assert_eq!(n("-1").try_abs(), Ok(n("1")));
    assert_eq!(one.try_neg(), Ok(n("-1")));
    assert_eq!(one.try_add(&one), Ok(n("2")));
    assert_eq!(one.try_sub(&two), Ok(n("-1")));
    assert_eq!(two.try_mul(&two), Ok(n("4")));
    assert_eq!(one.try_div(&two), Ok(n("0.5")));
    assert_eq!(n("5").try_rem(&two), Ok(n("1")));
    assert_eq!(two.try_mul_add(&two, &one), Ok(n("5")));
    assert_eq!(n("4").try_sqrt(), Ok(n("2")));
    assert_eq!(two.try_pow(&n("3")), Ok(n("8")));
    assert_eq!(n("3").try_hypot(&n("4")), Ok(n("5")));
    assert_eq!(zero.try_exp(), Ok(n("1")));
    assert_eq!(one.try_ln(), Ok(n("0")));
    assert_eq!(n("100").try_log10(), Ok(n("2")));
    assert_eq!(zero.try_sin(), Ok(n("0")));
    assert_eq!(zero.try_cos(), Ok(n("1")));
    assert_eq!(zero.try_tan(), Ok(n("0")));
    assert_eq!(zero.try_asin(), Ok(n("0")));
    assert_eq!(one.try_acos(), Ok(n("0")));
    assert_eq!(zero.try_atan(), Ok(n("0")));
    assert_eq!(zero.try_atan2(&one), Ok(n("0")));
    assert_eq!(T::try_e(), one.try_exp());
    assert_eq!(T::try_pi(), zero.try_atan2(&n("-1")));
}

#[test]
fn same_type_math() {
    arithmetic::<Decimal>();
    arithmetic::<d32>();
    arithmetic::<d64>();
    arithmetic::<d128>();
    arithmetic::<Fixed64<4>>();
    arithmetic::<Fixed96<8>>();
    arithmetic::<Fixed128<18>>();
    arithmetic::<DotNetDecimal>();
}

#[test]
fn mixed_operands() {
    let mut ctx = Context::DECIMAL128;
    let a = Fixed64::<2>::from_raw(300);
    let b = Dpd::<u32>::from_bid("4".parse().unwrap());
    let c = DotNetDecimal::new(false, 5, 0).unwrap();
    assert_eq!(ctx.hypot(&a, &b), Decimal::from(5));
    assert_eq!(ctx.fma(&a, &b, &c), Decimal::from(17));
    assert_eq!(ctx.mul(&a, &b), Decimal::from(12));
    assert_eq!(ctx.div(&a, &b), Decimal::new(75, 2));
    assert_eq!(ctx.sub(&a, &b), Decimal::from(-1));
    assert_eq!(ctx.rem(&c, &b), Decimal::ONE);
    let tiny = Fixed128::<32>::from_raw(1);
    let sum = ctx.add(&tiny, &d32::ONE);
    assert_eq!(sum.to_string(), "1.00000000000000000000000000000001");
    assert!(ctx.status().is_empty());
}

#[test]
fn fixed_limits_and_rounding() {
    type Cents = Fixed64<2>;
    let one = Cents::from_raw(100);
    assert_eq!(one.try_sin(), Ok(Cents::from_raw(84)));
    assert_eq!(
        one.try_div(&Cents::default()),
        Err(ConversionError::DivisionByZero)
    );
    assert_eq!(
        Cents::from_raw(-1).try_sqrt(),
        Err(ConversionError::NonFinite)
    );
    assert_eq!(
        Fixed96::<0>::from_raw(-(1 << 95)).unwrap().try_neg(),
        Err(ConversionError::Range)
    );
    assert_eq!(
        Fixed128::<0>::from_raw(i128::MIN).try_neg(),
        Err(ConversionError::Range)
    );
    assert_eq!(Fixed64::<40>::try_pi(), Err(ConversionError::Range));
    // 0.01 * 0.50 + 0.01 = 0.015 rounds to 0.02. Rounding the
    // product before the addition would lose the half cent.
    let cent = Cents::from_raw(1);
    assert_eq!(
        cent.try_mul_add(&Cents::from_raw(50), &cent),
        Ok(Cents::from_raw(2))
    );
    let max = Cents::from_raw(i64::MAX);
    assert_eq!(
        max.try_mul_add(&Cents::from_raw(200), &max.try_neg().unwrap()),
        Ok(max)
    );
}

#[test]
fn floating_operators() {
    macro_rules! check {
        ($t:ty) => {{
            let one = <$t>::ONE;
            let two = "2".parse::<$t>().unwrap();
            let mut x = <$t>::ZERO;
            x += &two;
            x -= &one;
            x *= &two;
            x /= &one;
            x %= &two;
            assert_eq!(x, <$t>::ZERO);
            x += <$t>::ONE;
            x *= "3".parse::<$t>().unwrap();
            x -= <$t>::ONE;
            x /= <$t>::ONE;
            x %= "3".parse::<$t>().unwrap();
            assert_eq!(x, two);
            let pair = [one, two];
            assert_eq!(pair.iter().sum::<$t>(), "3".parse::<$t>().unwrap());
            assert_eq!(pair.iter().product::<$t>(), x);
            assert_eq!(pair.into_iter().product::<$t>(), x);
            assert_eq!(core::iter::empty::<$t>().sum::<$t>(), <$t>::ZERO);
        }};
    }
    check!(Decimal);
    check!(d32);
    check!(d64);
    check!(d128);
}

#[test]
fn const_interchange_and_fixed() {
    const RAW: Dpd<u64> = Dpd::<u64>::from_bits(0x77ffff3fcff3fcff);
    const BID: d64 = RAW.decode();
    const VALUE: Decimal = BID.to_decimal();
    const CANONICAL: u64 = RAW.canonical().to_bits();
    const SUM: Result<Fixed64<2>, ConversionError> =
        Fixed64::from_raw(2).checked_add(Fixed64::from_raw(5));
    const CTX: Result<Context, decimal::InvalidContext> = Context::new(17);
    assert_eq!(CTX.unwrap().precision(), 17);
    assert_eq!(SUM.unwrap().raw(), 7);
    assert_eq!(VALUE, BID.to_decimal());
    assert_eq!(CANONICAL, 0x77fcff3fcff3fcff);
    assert!(!RAW.is_canonical());
    assert!(BID.is_canonical());
    assert_eq!(
        d64::from_le_bytes(BID.to_le_bytes()).to_bits(),
        BID.to_bits()
    );
    assert_eq!(Dpd::<u64>::from_be_bytes(RAW.to_be_bytes()), RAW);
    let n = d32::from_bits(0x6fff_ffff);
    assert!(!n.is_canonical());
    assert!(n.is_zero());
    assert_eq!(
        n.canonical().to_decimal().exponent(),
        n.to_decimal().exponent()
    );
    assert!(d128::SNAN.is_signaling());
    assert!(!d128::NAN.is_signaling());
    assert_eq!(d32::ONE.copy_sign(d32::NEG_INFINITY), -d32::ONE);
    let mut ctx = Context::DEFAULT.with_rounding(Rounding::Floor);
    ctx.raise(Status::ROUNDED);
    assert_eq!(ctx.clear_status(), Status::ROUNDED);
}

#[test]
fn cross_format_conversion() {
    type Cents = Fixed96<2>;
    let x = Cents::from_raw(123456789).unwrap();
    assert_eq!(d32::try_from_exact(&x), Err(ConversionError::Inexact));
    let y = d64::try_from_exact(&x).unwrap();
    let bits = Dpd::<u64>::from_bid(y);
    assert_eq!(
        Decimal::try_from_exact(&bits).unwrap().to_string(),
        "1234567.89"
    );
    let z = DotNetDecimal::try_from_exact(&bits).unwrap();
    assert_eq!(Cents::try_from_exact(&z), Ok(x));
    assert_eq!(
        Cents::try_from_exact(&d32::INFINITY),
        Err(ConversionError::NonFinite)
    );
    assert_eq!(
        Fixed128::<0>::from_raw(i128::MIN).try_abs(),
        Err(ConversionError::Range)
    );
    let nan = "-sNaN123".parse::<d32>().unwrap();
    assert_eq!(d128::try_from_exact(&nan).unwrap().to_string(), "-sNaN123");
    assert_eq!(nan.try_abs().unwrap().to_string(), "sNaN123");
}
