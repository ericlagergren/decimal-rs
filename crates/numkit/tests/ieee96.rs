//! IEEE 754 Table 3.6 evaluated at k=96.
use numkit::{Bid96 as B, Bits96, Dpd, Dpd96 as D, ExactDot, ExactSum, Rounding::HalfEven, Status};

#[test]
fn wire() {
    assert_eq!(size_of::<B>(), 12);
    assert_eq!(size_of::<D>(), 12);
    assert_eq!(B::MAX_COEFFICIENT.to_u128(), 10u128.pow(25) - 1);
    assert!(Bits96::try_from(1u128 << 96).is_err());
    assert_eq!(B::ONE.to_bits().to_u128(), (1559u128 << 83) | 1);
    assert_eq!(
        D::ONE.to_bits().to_u128(),
        (8u128 << 90) | (535u128 << 80) | 1
    );
    assert_eq!(D::INFINITY.to_bits().to_u128(), 30u128 << 90);
    let mut seed = 7331u128;
    for _ in 0..8192 {
        seed ^= seed << 23;
        seed ^= seed >> 17;
        seed ^= seed << 26;
        let bits = Bits96::try_from(seed >> 32).unwrap();
        let b = B::from_bits(bits);
        let d = D::from_bits(bits);
        assert_eq!(D::from_be_bytes(d.to_be_bytes()).to_bits(), bits);
        assert_eq!(B::from_le_bytes(b.to_le_bytes()).to_bits(), bits);
        assert_eq!(D::from(B::from(d)).to_bits(), d.canonical().to_bits());
        assert_eq!(B::from(D::from(b)).to_bits(), b.canonical().to_bits());
        assert_eq!((-(-Dpd(bits))).to_bits(), bits);
    }
}

#[test]
fn arithmetic_and_flags() {
    let third = B::ONE / "3".parse::<D>().unwrap();
    assert_eq!(third.to_string(), "0.3333333333333333333333333");
    assert_eq!(
        B::parse_exact("1E-1559").unwrap(),
        B::MIN_POSITIVE_SUBNORMAL
    );
    let (tiny, f) = D::parse_round("5E-1560", HalfEven).unwrap();
    assert!(tiny.is_zero());
    assert!(f.contains(Status::UNDERFLOW | Status::SUBNORMAL | Status::ROUNDED | Status::INEXACT));
    let (large, f) = B::MAX.mul_round("10".parse::<B>().unwrap(), HalfEven);
    assert!(large.is_infinite());
    assert!(f.contains(Status::OVERFLOW | Status::ROUNDED | Status::INEXACT));
    assert_eq!(
        "2".parse::<D>().unwrap().sqrt().to_string(),
        "1.414213562373095048801689"
    );
    let mut sum = ExactSum::<B>::new();
    for x in [B::MAX, B::MIN_POSITIVE_SUBNORMAL, B::MIN] {
        sum.push(x).unwrap();
    }
    assert_eq!(sum.finish_round(HalfEven).0, B::MIN_POSITIVE_SUBNORMAL);
    let mut dot = ExactDot::<D>::new();
    for (a, b) in [(D::MAX, D::MAX), (D::ONE, D::ONE), (D::MIN, D::MAX)] {
        dot.add_product(a, b).unwrap();
    }
    assert_eq!(dot.finish_round(HalfEven).0, D::ONE);
}

#[cfg(feature = "alloc")]
#[test]
fn compare_with_arbitrary_precision() {
    use numkit::{Context, Rounding};
    let inputs = [
        "1.000000000000000000000001",
        "-9.999999999999999999999999",
        "1E-1559",
        "1E1536",
        "7.25",
        "-5.20202020202020202020202E-1530",
    ];
    for mode in [
        HalfEven,
        Rounding::Up,
        Rounding::Down,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
        Rounding::Floor,
        Rounding::Ceiling,
        Rounding::ZeroFiveUp,
    ] {
        for x in inputs {
            let a = x.parse::<B>().unwrap();
            for y in inputs {
                let b = y.parse::<D>().unwrap();
                let mut cx = Context::DECIMAL96.with_rounding(mode);
                macro_rules! compare {
                    ($op:ident,$actual:expr,$expected:expr) => {{
                        let (value, flags) = $actual;
                        let exact = $expected;
                        assert_eq!(
                            value.to_decimal().to_string(),
                            exact.to_string(),
                            "{} {x} {y} {mode:?}",
                            stringify!($op)
                        );
                        assert_eq!(
                            flags,
                            cx.clear_status(),
                            "{} {x} {y} {mode:?}",
                            stringify!($op)
                        );
                    }};
                }
                compare!(mul, a.mul_round(b, mode), cx.mul(&a, &b));
                compare!(div, a.div_round(b, mode), cx.div(&a, &b));
                compare!(add, a.add_round(b, mode), cx.add(&a, &b));
                compare!(fma, a.mul_add_round(b, -a, mode), cx.fma(&a, &b, &-a));
            }
        }
    }
}
