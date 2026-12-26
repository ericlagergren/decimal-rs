//! Text in human-readable formats and bytes in all others.
#![cfg(test)]

use core::fmt::Debug;

use numkit::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DecimalInterchange, DotNetDecimal, Dpd32,
    Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256, deserialize_exact,
};
use serde::{Deserialize, Serialize, de::DeserializeOwned};

/// Postcard writes a length and the unchanged byte string.
fn bytes<T: Serialize>(x: &T) -> Vec<u8> {
    let out = postcard::to_allocvec(x).unwrap();
    let (&n, body) = out.split_first().unwrap();
    assert_eq!(usize::from(n), body.len());
    body.to_vec()
}

fn read<T: DeserializeOwned>(body: &[u8]) -> Option<T> {
    let mut raw = vec![u8::try_from(body.len()).unwrap()];
    raw.extend_from_slice(body);
    postcard::from_bytes(&raw).ok()
}

/// The text also distinguishes quanta, signed zeros and NaN diagnostics.
fn round_trip<T: Serialize + DeserializeOwned + ToString>(x: &T) {
    let text = x.to_string();
    assert_eq!(serde_json::to_string(x).unwrap(), format!("{text:?}"));
    let y: T = serde_json::from_str(&format!("{text:?}")).unwrap();
    assert_eq!(y.to_string(), text);
    assert_eq!(read::<T>(&bytes(x)).unwrap().to_string(), text);
    let mut cbor = Vec::new();
    ciborium::into_writer(x, &mut cbor).unwrap();
    assert_eq!(cbor.first().unwrap() >> 5, 2, "CBOR major type 2 is bytes");
    let y: T = ciborium::from_reader(cbor.as_slice()).unwrap();
    assert_eq!(y.to_string(), text);
}

#[test]
fn ieee_words() {
    fn check<T>()
    where
        T: DecimalInterchange + Serialize + DeserializeOwned + ToString + core::str::FromStr,
        T::Err: Debug,
    {
        for x in [
            T::ZERO,
            T::ONE,
            T::MIN,
            T::MAX,
            T::MIN_POSITIVE_SUBNORMAL,
            T::INFINITY,
            T::NEG_INFINITY,
            T::NAN,
            T::SNAN,
        ] {
            round_trip(&x);
            assert_eq!(bytes(&x), x.to_be_bytes().as_ref());
        }
        for s in ["-0.00", "1.500", "-NaN123", "sNaN7"] {
            round_trip(&s.parse::<T>().unwrap());
        }
        let long = [&bytes(&T::ONE), [0].as_slice()].concat();
        assert!(read::<T>(&long).is_none());
        assert!(read::<T>(&long[..long.len() - 2]).is_none());
    }
    check::<Bid32>();
    check::<Bid64>();
    check::<Bid96>();
    check::<Bid128>();
    check::<Bid256>();
    check::<Dpd32>();
    check::<Dpd64>();
    check::<Dpd96>();
    check::<Dpd128>();
    check::<Dpd256>();
}

/// A redundant declet survives, as `from_bits` promises.
#[test]
fn noncanonical_bits() {
    let x = Dpd64::from_bits(Dpd64::ONE.to_bits() | 0x3ff);
    assert!(!x.is_canonical());
    assert_eq!(read::<Dpd64>(&bytes(&x)).unwrap().to_bits(), x.to_bits());
}

#[test]
fn scaled_values() {
    fn check<T: Serialize + DeserializeOwned + ToString>(values: &[T]) {
        values.iter().for_each(round_trip);
    }
    check(&[Fixed32::<2>::MIN, Fixed32::MAX, Fixed32::ZERO]);
    check(&[Fixed64::<-3>::MIN, Fixed64::MAX, Fixed64::ZERO]);
    check(&[Fixed96::<28>::MIN, Fixed96::MAX, Fixed96::ZERO]);
    check(&[Fixed128::<{ i16::MAX }>::MIN, Fixed128::MAX, Fixed128::ZERO]);
    check(&[Fixed256::<{ i16::MIN }>::MIN, Fixed256::MAX, Fixed256::ZERO]);
    check(&[Numeric::<76, 10>::MIN, Numeric::MAX, Numeric::ZERO]);
    check(&[Compact64::MIN, Compact64::MAX, Compact64::ZERO]);
    check(&["-0.00", "12.3400", "-1"].map(|s| s.parse::<DotNetDecimal>().unwrap()));
    check(&[DotNetDecimal::MIN, DotNetDecimal::MAX]);
}

/// Text with an exponent near 2^31 is slow to expand, so compare fields.
#[test]
fn runtime_scales() {
    for scale in [i32::MIN, -1, 0, 1, 127, 128, i32::MAX] {
        for n in [0, 1, -1, 1000, -(1 << 95), (1 << 95) - 1] {
            let x = Scaled96::new(n, scale).unwrap();
            let y: Scaled96 = read(&bytes(&x)).unwrap();
            assert_eq!((y.coefficient(), y.scale()), (n, scale));
            let x = Scaled128::new(n, scale);
            let y: Scaled128 = read(&bytes(&x)).unwrap();
            assert_eq!((y.coefficient(), y.scale()), (n, scale));
        }
        for x in [Scaled256::MIN, Scaled256::MAX, Scaled256::ZERO] {
            let x = Scaled256::new(x.raw(), scale);
            let y: Scaled256 = read(&bytes(&x)).unwrap();
            assert_eq!((y.raw(), y.scale()), (x.raw(), scale));
        }
    }
}

/// These bytes are the wire format.
#[test]
fn layout() {
    assert_eq!(bytes(&Bid32::ONE), [0x32, 0x80, 0, 1]);
    assert_eq!(
        bytes(&Compact64::new(-1, 2).unwrap()),
        [0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 2]
    );
    assert_eq!(
        bytes(&"-1.5".parse::<DotNetDecimal>().unwrap()),
        [0x80, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 15]
    );
    // One exponent byte, positive, 10^-2, 12345.
    assert_eq!(bytes(&Fixed64::<2>::from_raw(12345)), [1, 0xfe, 0x30, 0x39]);
    assert_eq!(bytes(&Fixed64::<2>::from_raw(-1)), [0x81, 0xfe, 1]);
    assert_eq!(bytes(&Fixed64::<0>::from_raw(128)), [0, 128]);
    assert_eq!(bytes(&Fixed64::<0>::ZERO), [0]);
    assert_eq!(bytes(&Fixed32::<-128>::from_raw(1)), [2, 0, 128, 1]);
}

/// All types with this layout can read each other, but only exactly.
#[test]
fn scale_changes() {
    let cents = bytes(&Fixed64::<2>::from_raw(1230));
    assert_eq!(read::<Fixed64<4>>(&cents).unwrap().raw(), 123_000);
    assert_eq!(read::<Fixed32<1>>(&cents).unwrap().raw(), 123);
    assert!(read::<Fixed64<0>>(&cents).is_none());
    assert!(read::<Numeric<3, 2>>(&cents).is_none());
    let x: Scaled128 = read(&cents).unwrap();
    assert_eq!((x.coefficient(), x.scale()), (1230, 2));
}

#[test]
fn malformed() {
    for raw in [
        [].as_slice(),
        &[0x40, 1],                         // reserved bit
        &[1],                               // missing exponent
        &[1, 0],                            // zero exponent spelled out
        &[2, 0, 1],                         // redundant exponent byte
        &[2, 0xff, 0xff],                   // same for a negative exponent
        &[9, 1, 0, 0, 0, 0, 0, 0, 0, 0],    // exponent beyond 64 bits
        &[0, 0],                            // redundant coefficient byte
        &[0x11, 1],                         // infinity with an exponent
        &[0x10, 1],                         // infinity with a payload
        &[0x21, 1],                         // NaN with an exponent
        &[0x10],                            // infinity in a finite type
        &[0x20],                            // NaN in a finite type
        &[8, 0x80, 0, 0, 0, 0, 0, 0, 0, 1], // extreme exponents
        &[8, 0x7f, 255, 255, 255, 255, 255, 255, 255, 1],
        &[8, 0x80, 0, 0, 0, 0, 0, 0, 0],
    ] {
        assert!(read::<Fixed64<2>>(raw).is_none(), "{raw:?}");
        assert!(read::<Fixed256<2>>(raw).is_none(), "{raw:?}");
        assert!(read::<Scaled128>(raw).is_none(), "{raw:?}");
        assert!(read::<Scaled256>(raw).is_none(), "{raw:?}");
    }
    let mut wide = vec![0];
    wide.extend([255; 33]);
    assert!(read::<Scaled256>(&wide).is_none());
    wide.pop();
    assert!(
        read::<Scaled256>(&wide).is_none(),
        "beyond the signed range"
    );
    // A set reserved bit in the flags word.
    let mut raw = bytes(&DotNetDecimal::ONE);
    raw[3] = 1;
    assert!(read::<DotNetDecimal>(&raw).is_none());
}

/// Serde buffers these fields and then reports a human-readable format.
#[test]
fn buffered_fields() {
    #[derive(Debug, Deserialize, PartialEq, Serialize)]
    struct Inner {
        price: Fixed64<2>,
        #[serde(deserialize_with = "deserialize_exact")]
        rate: Bid64,
    }
    #[derive(Debug, Deserialize, PartialEq, Serialize)]
    struct Outer {
        #[serde(flatten)]
        inner: Inner,
    }
    let x = Outer {
        inner: Inner {
            price: Fixed64::from_raw(1999),
            rate: "0.0825".parse().unwrap(),
        },
    };
    let mut cbor = Vec::new();
    ciborium::into_writer(&x, &mut cbor).unwrap();
    assert_eq!(
        ciborium::from_reader::<Outer, _>(cbor.as_slice()).unwrap(),
        x
    );
    let json = serde_json::to_string(&x).unwrap();
    assert_eq!(json, r#"{"price":"19.99","rate":"0.0825"}"#);
    assert_eq!(serde_json::from_str::<Outer>(&json).unwrap(), x);
}

/// Bytes carry the word itself, so exact input has nothing to reject.
#[test]
fn exact_words() {
    #[derive(Deserialize)]
    struct Exact(#[serde(deserialize_with = "deserialize_exact")] Bid32);

    let raw = postcard::to_allocvec(&Bid32::MAX).unwrap();
    let Exact(x) = postcard::from_bytes(&raw).unwrap();
    assert_eq!(x, Bid32::MAX);
    assert!(postcard::from_bytes::<Exact>(&[3, 0, 0, 0]).is_err());
    assert!(serde_json::from_str::<Exact>(r#""1.2345678""#).is_err());
}

#[cfg(feature = "alloc")]
#[test]
fn arbitrary_precision() {
    use numkit::{Decimal, MAX_EXPONENT};

    for s in [
        "0",
        "-0.000",
        "1E+300",
        "1E-300",
        "-Infinity",
        "NaN",
        "-sNaN42",
        "340282366920938463463374607431768211455",
        "340282366920938463463374607431768211456.0",
        "-12345678901234567890123456789012345678901234567890.123",
    ] {
        round_trip(&s.parse::<Decimal>().unwrap());
    }
    for exponent in [-MAX_EXPONENT, MAX_EXPONENT] {
        let x = Decimal::from_parts(true, 7u8.into(), exponent).unwrap();
        let y: Decimal = read(&bytes(&x)).unwrap();
        assert!(y.total_cmp(&x).is_eq());
    }
    assert_eq!(
        bytes(&"12.34".parse::<Decimal>().unwrap()),
        [1, 0xfe, 4, 0xd2]
    );
    assert_eq!(bytes(&-Decimal::ZERO), [0x80]);
    assert_eq!(bytes(&"NaN9".parse::<Decimal>().unwrap()), [0x20, 9]);
    // Fixed-point values use the same layout.
    let x: Decimal = read(&bytes(&Fixed64::<2>::from_raw(1230))).unwrap();
    assert_eq!(x.to_string(), "12.30");
    for raw in [
        [].as_slice(),
        &[0x40],
        &[0x10, 1],
        &[0x21, 1],
        &[1, 0],
        &[8, 0x80, 0, 0, 0, 0, 0, 0, 0, 1],
    ] {
        assert!(read::<Decimal>(raw).is_none(), "{raw:?}");
    }
}

#[cfg(feature = "alloc")]
#[test]
fn decimal_binary_coefficient_limit() {
    use numkit::Decimal;

    // Postcard encodes a byte slice as its length followed by the bytes.
    // The coefficient alone exceeds ceil(10_000_000 * log2(10) / 8) by one.
    let mut body = vec![1u8; 1 + 4_152_412];
    for header in [0x00, 0x20, 0xb0] {
        body[0] = header;
        let raw = postcard::to_allocvec(body.as_slice()).unwrap();
        assert!(postcard::from_bytes::<Decimal>(&raw).is_err());
    }

    // Decimal still accepts coefficients much larger than the fixed types.
    let x: Decimal = format!("-{}00e-120", "9".repeat(512)).parse().unwrap();
    let raw = postcard::to_allocvec(&x).unwrap();
    let y: Decimal = postcard::from_bytes(&raw).unwrap();
    assert!(y.total_cmp(&x).is_eq());
}

#[cfg(feature = "alloc")]
#[test]
#[ignore = "converts ten million digits between decimal and binary, run in release mode"]
fn decimal_binary_last_byte() {
    use numkit::{Decimal, MAX_PRECISION};

    let mut digits = "9".repeat(MAX_PRECISION);
    let x: Decimal = digits.parse().unwrap();
    let mut raw = postcard::to_allocvec(&x).unwrap();
    let y: Decimal = postcard::from_bytes(&raw).unwrap();
    assert!(y.total_cmp(&x).is_eq());

    // The same byte count also admits coefficients above 10^MAX_PRECISION.
    let start = raw.len() - 4_152_411;
    raw[start..].fill(0xff);
    assert!(postcard::from_bytes::<Decimal>(&raw).is_err());
    digits.push('0');
    assert!(postcard::to_allocvec(&digits.parse::<Decimal>().unwrap()).is_err());
}
