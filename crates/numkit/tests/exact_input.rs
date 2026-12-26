//! Check the difference between numerical and quantum-preserving conversion.
#![cfg(test)]

use numkit::{
    Bid32, Bid64, Bid128, ConversionError, DecimalInterchange, Dpd32, Dpd64, Dpd128, Rounding,
    Status,
};

fn check<T: DecimalInterchange + core::fmt::Debug>() {
    let zeros = "0".repeat(T::DIGITS);
    let exact = format!("1.{zeros}");
    let one = T::parse_exact("1").unwrap();
    let (x, f) = T::parse_round(&exact, Rounding::HalfEven).unwrap();
    assert_eq!(x, one);
    assert_eq!(f, Status::ROUNDED);
    assert_eq!(T::parse_exact(&exact), Ok(one));
    assert_eq!(T::parse_quantum(&exact), Err(ConversionError::Inexact));
    let tie = format!("1.{}5", "0".repeat(T::DIGITS - 1));
    let beyond = format!("{tie}{}1", "0".repeat(100));
    assert_eq!(T::parse_round(&tie, Rounding::HalfEven).unwrap().0, one);
    for (mode, up) in [
        (Rounding::HalfEven, true),
        (Rounding::HalfUp, true),
        (Rounding::HalfDown, true),
        (Rounding::HalfCeiling, true),
        (Rounding::HalfFloor, true),
        (Rounding::Up, true),
        (Rounding::Ceiling, true),
        (Rounding::Floor, false),
        (Rounding::Down, false),
        (Rounding::ZeroFiveUp, true),
    ] {
        let (x, f) = T::parse_round(&beyond, mode).unwrap();
        assert_eq!(x, if up { one.next_up() } else { one });
        assert_eq!(f, Status::ROUNDED | Status::INEXACT);
    }
    assert_eq!(T::parse_exact(&beyond), Err(ConversionError::Inexact));
    let tiny = format!("1e{}", T::EMIN + 1 - T::DIGITS as i64);
    let (_, f) = T::parse_round(&tiny, Rounding::HalfEven).unwrap();
    assert_eq!(f, Status::SUBNORMAL);
    assert!(T::parse_quantum(&tiny).is_ok());
    let huge = format!("1e{}", T::EMAX + 1);
    assert_eq!(T::parse_exact(&huge), Err(ConversionError::Range));
    let (x, f) = T::parse_round(&huge, Rounding::Down).unwrap();
    assert!(x.is_finite());
    assert_eq!(f, Status::OVERFLOW | Status::ROUNDED | Status::INEXACT);
    let zero = T::parse_exact("-0e-99999").unwrap();
    assert!(zero.is_sign_negative() && zero.is_zero());
    assert!(T::parse_quantum("-0e-99999").is_err());
    assert_eq!(T::parse_quantum("-0.00").unwrap().exponent(), -2);
    assert!(T::parse_quantum("-sNaN23").unwrap().is_signaling());
    assert!(T::parse_exact("-Inf").unwrap().is_infinite());
    for s in [
        "1e+",
        "😃",
        "1.2.3",
        "nan1234567890123456789012345678901234",
    ] {
        assert_eq!(T::parse_exact(s), Err(ConversionError::Invalid));
    }
}

#[test]
fn both_encodings() {
    check::<Bid32>();
    check::<Dpd32>();
    check::<Bid64>();
    check::<Dpd64>();
    check::<Bid128>();
    check::<Dpd128>();
}

#[cfg(feature = "serde")]
#[test]
fn strict_field_is_opt_in() {
    use serde::{
        Deserialize,
        de::value::{Error, StrDeserializer},
    };
    let s = StrDeserializer::<Error>::new("1.0000000000000001");
    assert_eq!(Bid64::deserialize(s).unwrap(), Bid64::ONE);
    assert!(numkit::deserialize_exact::<_, Bid64>(s).is_err());
    assert!(numkit::deserialize_exact::<_, Dpd64>(StrDeserializer::<Error>::new("1.00")).is_ok());
}
