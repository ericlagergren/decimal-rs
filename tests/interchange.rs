//! The two encodings must agree on the value, quantum and diagnostics.

use decimal::{
    Bid32, Bid64, Bid128, ConversionError, DecimalConvert, DecimalRoots, DecimalTrig, Dpd, Dpd32,
    Dpd64, Dpd128, Fixed64, Rounding, Status,
};

#[test]
fn native_words() {
    macro_rules! check {
        ($bid:ty, $dpd:ty, $word:ty, $zero:expr) => {{
            const ZERO: $dpd = <$dpd>::from_bid_bits(<$bid>::ZERO.to_bits());
            const ONE: $bid = <$bid>::from_dpd_bits(<$dpd>::ONE.to_bits());
            assert_eq!(size_of::<$dpd>(), size_of::<$word>());
            assert_eq!(ZERO.to_bits(), $zero);
            assert_eq!(<$dpd>::ZERO.to_bits(), $zero);
            assert_eq!(<$dpd>::ONE.to_bits(), $zero + 1);
            assert_eq!(ONE, <$bid>::ONE);
            assert_eq!(<$dpd>::MIN_POSITIVE_SUBNORMAL.to_bits(), 1);
            assert_eq!(<$dpd>::DIGITS, <$bid>::DIGITS);
            assert_eq!(<$dpd>::EMIN, <$bid>::EMIN);
            assert_eq!(<$dpd>::EMAX, <$bid>::EMAX);
            assert_eq!(<$dpd>::MAX_COEFFICIENT, <$bid>::MAX_COEFFICIENT);
            // A redundant encoding of 999 changes only the raw word.
            let raw = Dpd::<$word>::from_bits($zero | 0x3ff);
            let x = <$dpd>::from(raw);
            assert!(!x.is_canonical());
            assert_eq!(x, x.canonical());
            assert_ne!(raw, raw.canonical());
            assert_eq!(Dpd::from(x), raw);
            assert_eq!(<$bid>::from(raw).to_bits(), x.to_bid_bits());
            assert_eq!(Dpd::from(<$bid>::from(raw)), raw.canonical());
            assert_eq!((-x).abs().to_bits(), x.to_bits());
            assert_eq!(x.copy_sign(<$dpd>::NEG_INFINITY).to_bits(), (-x).to_bits());
            assert_eq!(
                <$dpd>::from_be_bytes(x.to_be_bytes()).to_bits(),
                x.to_bits()
            );
            assert_eq!(
                <$dpd>::from_le_bytes(x.to_le_bytes()).to_bits(),
                x.to_bits()
            );
            assert_eq!((x + ZERO).to_bits(), raw.canonical().to_bits());
            assert_eq!(x.to_string(), "999");
            assert_eq!(x.to_bid_bits(), raw.decode().to_bits());
            assert_eq!(
                <$dpd>::from(raw.decode()).to_bits(),
                x.canonical().to_bits()
            );
            assert_eq!(<$bid>::from(x).to_bits(), x.to_bid_bits());
            assert_eq!(-ZERO, ZERO);
            assert!((-ZERO).total_cmp(&ZERO).is_lt());
            assert!(<$dpd>::NAN.partial_cmp(&ZERO).is_none());
            assert_ne!(<$dpd>::NAN, <$dpd>::NAN);
            let snan = "-sNaN123".parse::<$dpd>().unwrap();
            let (z, flags) = snan.add_round(ZERO, Rounding::HalfEven);
            assert_eq!(flags, Status::INVALID_OPERATION);
            assert_eq!(z.to_string(), "-NaN123");
            assert_eq!(snan.try_sin().unwrap().to_bits(), z.to_bits());
            assert_eq!(
                snan.try_hypot(&<$dpd>::INFINITY).unwrap().to_bits(),
                z.to_bits()
            );
            let (z, flags) = <$dpd>::ONE.div_round(-ZERO, Rounding::HalfEven);
            assert_eq!(z, <$dpd>::NEG_INFINITY);
            assert_eq!(flags, Status::DIVISION_BY_ZERO);
        }};
    }
    check!(Bid32, Dpd32, u32, 0x2250_0000u32);
    check!(Bid64, Dpd64, u64, 0x2238_0000_0000_0000u64);
    check!(
        Bid128,
        Dpd128,
        u128,
        0x2208_0000_0000_0000_0000_0000_0000_0000u128
    );
}

#[test]
fn exact_conversions() {
    let x = "-123.4500".parse::<Dpd32>().unwrap();
    let y = Bid64::try_from_exact(&x).unwrap();
    let z = Dpd128::try_from_exact(&y).unwrap();
    assert_eq!(z.to_string(), "-123.4500");
    assert_eq!(Dpd32::try_from_exact(&z).unwrap().to_bits(), x.to_bits());
    let cents = Fixed64::<2>::try_from_exact(&z).unwrap();
    assert_eq!(cents.raw(), -12345);
    assert_eq!(
        Dpd64::try_from_exact(&cents).unwrap().to_string(),
        "-123.45"
    );
    assert_eq!(
        Dpd32::try_from_exact(&Bid128::MIN_POSITIVE_SUBNORMAL),
        Err(ConversionError::Inexact)
    );
    assert_eq!(
        Bid32::try_from_exact(&"NaN1234567".parse::<Dpd64>().unwrap()),
        Err(ConversionError::Inexact)
    );
}

#[test]
fn literal_boundaries() {
    for s in [
        "😀", "na😀", "sNa😀", "sNaNé", "NaN٠", "1eé", "1e", "+-", "-☃",
    ] {
        assert!(s.parse::<Bid64>().is_err(), "{s}");
        assert!(s.parse::<Dpd64>().is_err(), "{s}");
        assert!(s.parse::<Fixed64<2>>().is_err(), "{s}");
        #[cfg(feature = "alloc")]
        assert!(s.parse::<decimal::Decimal>().is_err(), "{s}");
    }
    assert_eq!("-SnAn001".parse::<Dpd64>().unwrap().to_string(), "-sNaN1");
    assert_eq!("+nAn".parse::<Bid64>().unwrap().to_string(), "NaN");
    assert_eq!("iNfInItY".parse::<Dpd32>().unwrap(), Dpd32::INFINITY);
}

#[cfg(feature = "serde")]
#[test]
fn decimal_strings() {
    use serde::{
        Serialize,
        de::{
            DeserializeOwned,
            value::{Error, StrDeserializer},
        },
    };

    fn check<T: Serialize + DeserializeOwned + core::fmt::Display>() {
        for s in ["-0.00", "-sNaN123", "12.300", "Infinity"] {
            let value = T::deserialize(StrDeserializer::<Error>::new(s)).unwrap();
            assert_eq!(value.to_string(), s);
        }
        assert!(T::deserialize(StrDeserializer::<Error>::new("1e")).is_err());
    }

    check::<Bid32>();
    check::<Bid64>();
    check::<Bid128>();
    check::<Dpd32>();
    check::<Dpd64>();
    check::<Dpd128>();
    #[cfg(feature = "alloc")]
    check::<decimal::Decimal>();
}
