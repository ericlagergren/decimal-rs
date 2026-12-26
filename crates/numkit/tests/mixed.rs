//! Cross-encoding arithmetic, storage and single-rounding conversions.

use numkit::{
    Bid32, Bid64, Bid128, ConversionError, DecimalConvert, DecimalEncoding, DecimalInterchange,
    Dpd32, Dpd64, Dpd128, Fixed64, Fixed256, Rounding, Status,
};

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Down,
    Rounding::Up,
    Rounding::Floor,
    Rounding::Ceiling,
    Rounding::ZeroFiveUp,
];

/// Preserve raw bits at the wire boundary. Only explicitly converting
/// encodings may discard redundant bits.
fn encoding<T: DecimalEncoding>(x: T) {
    assert!(T::from_be_bytes(x.to_be_bytes()).to_bits() == x.to_bits());
    assert!(T::from_le_bytes(x.to_le_bytes()).to_bits() == x.to_bits());
    let canonical = x.canonical();
    assert!(canonical.is_canonical());
    assert!(T::from_bid_bits(x.to_bid_bits()).to_bits() == canonical.to_bits());
    assert!(T::from_dpd_bits(x.to_dpd_bits()).to_bits() == canonical.to_bits());
}

/// Compare even the sign and payload of a NaN, and the quantum of zero.
fn check<T: DecimalInterchange>(a: (T, Status), b: (T, Status)) {
    assert_eq!(a.1, b.1);
    assert!(a.0.to_bits() == b.0.to_bits());
}

fn rounded<L, R>(x: L, y: R, z: R)
where
    L: DecimalInterchange + From<R>,
    R: DecimalEncoding<Bits = L::Bits>,
{
    let (a, b) = (L::from(y), L::from(z));
    for r in MODES {
        check(x.add_round(y, r), x.add_round(a, r));
        check(x.sub_round(y, r), x.sub_round(a, r));
        check(x.mul_round(y, r), x.mul_round(a, r));
        check(x.div_round(y, r), x.div_round(a, r));
        check(x.rem_round(y, r), x.rem_round(a, r));
        check(x.mul_add_round(y, z, r), x.mul_add_round(a, b, r));
        check(x.mul_add_round(a, z, r), x.mul_add_round(a, b, r));
    }
}

#[test]
fn mixed_words() {
    macro_rules! exercise {
        ($lhs:ty, $rhs:ty) => {{
            for x in [<$lhs>::ONE, -<$lhs>::ZERO, <$lhs>::MAX, <$lhs>::MIN_POSITIVE_SUBNORMAL, <$lhs>::INFINITY, <$lhs>::SNAN] {
                for y in [
                    "-3.75".parse::<$rhs>().unwrap(),
                    "-sNaN123".parse().unwrap(),
                    <$rhs>::ZERO,
                    <$rhs>::MIN,
                    <$rhs>::NEG_INFINITY,
                    <$rhs>::from_bits(!0),
                ] {
                    encoding(y);
                    rounded(x, y, -y);
                    macro_rules! compare {
                        ($op:tt, $assign:tt) => {{
                            let bits = (x $op <$lhs>::from(y)).to_bits();
                            assert_eq!((x $op y).to_bits(), bits);
                            let (a, b) = (&x, &y);
                            assert_eq!((a $op y).to_bits(), bits);
                            assert_eq!((x $op b).to_bits(), bits);
                            assert_eq!((a $op b).to_bits(), bits);
                            let mut v = x;
                            v $assign y;
                            assert_eq!(v.to_bits(), bits);
                            v = x;
                            v $assign b;
                            assert_eq!(v.to_bits(), bits);
                        }};
                    }
                    compare!(+, +=);
                    compare!(-, -=);
                    compare!(*, *=);
                    compare!(/, /=);
                    compare!(%, %=);
                }
            }
        }};
    }
    exercise!(Bid32, Dpd32);
    exercise!(Dpd32, Bid32);
    exercise!(Bid64, Dpd64);
    exercise!(Dpd64, Bid64);
    exercise!(Bid128, Dpd128);
    exercise!(Dpd128, Bid128);
}

#[test]
fn rounded_destinations() {
    type Cents = Fixed64<2>;
    // Discarding the low limb before conversion would produce a false tie.
    let x = "1.24500000000000000000000000000000000000000000000001"
        .parse::<Fixed256<50>>()
        .unwrap();
    assert_eq!(Cents::try_from_exact(&x), Err(ConversionError::Inexact));
    assert_eq!(
        Cents::try_from_rounded(&x, Rounding::HalfEven)
            .unwrap()
            .raw(),
        125
    );
    assert_eq!(
        Cents::try_from_rounded(&x, Rounding::Down).unwrap().raw(),
        124
    );
    assert_eq!(
        Cents::try_from_rounded(&Bid32::NAN, Rounding::Up),
        Err(ConversionError::NonFinite)
    );
    assert_eq!(
        Cents::try_from_rounded(&Dpd128::MAX, Rounding::Up),
        Err(ConversionError::Range)
    );
    let s = "-sNaN12345678".parse::<Bid64>().unwrap();
    let (z, status) = Dpd32::try_from_with_status(&s, Rounding::Down).unwrap();
    assert_eq!(
        z.to_bits(),
        "-sNaN345678".parse::<Dpd32>().unwrap().to_bits()
    );
    assert!(status.is_empty());
    let (z, status) = Bid32::try_from_with_status(&Dpd128::MAX, Rounding::Down).unwrap();
    assert_eq!(z, Bid32::MAX);
    assert_eq!(status, Status::OVERFLOW | Status::INEXACT | Status::ROUNDED);
}

#[cfg(feature = "alloc")]
#[test]
fn compare_with_context() {
    use numkit::Decimal;

    for input in [
        "0E+9999",
        "-0E-9999",
        "-1.2345675",
        "1.0000000000000015",
        "-9.9999995E-96",
        "5E-399",
        "5E-6177",
        "1E+6144",
        "1E+7000",
        "-Infinity",
        "-sNaN123456789012345",
        "NaN123456789012345678901234567890123456789012345",
        "1.24500000000000000000000000000000000000000000000001",
    ] {
        let x = input.parse::<Decimal>().unwrap();
        for r in MODES {
            macro_rules! compare {
                ($t:ty) => {{
                    let expected = <$t>::round_from(&x, r);
                    check(<$t>::try_from_with_status(&x, r).unwrap(), expected);
                    assert_eq!(
                        <$t>::try_from_rounded(&x, r).unwrap().to_bits(),
                        expected.0.to_bits()
                    );
                }};
            }
            compare!(Bid32);
            compare!(Dpd32);
            compare!(Bid64);
            compare!(Dpd64);
            compare!(Bid128);
            compare!(Dpd128);
            assert_eq!(
                Fixed64::<2>::try_from_rounded(&x, r),
                Fixed64::<2>::round_from(&x, r)
            );
        }
    }
}
