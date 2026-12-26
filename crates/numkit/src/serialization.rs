//! Serde representations for decimal values.
//!
//! Human-readable serializers receive decimal text. Binary serializers receive
//! a byte string whose layout depends on the type family. Preserve signed
//! zero, the exponent and NaN diagnostics where the type supports them.
//! Unquoted JSON numbers use a separate opt-in adapter.

#[cfg(feature = "alloc")]
use alloc::vec::Vec;
use core::{fmt, marker::PhantomData, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Kind, Numeric,
    Rational32, Rational64, Rational128, Rational256, Scaled96, Scaled128, Scaled256,
    bounded::{Value, Wide},
};

/// Payload for formats that are not human-readable.
///
/// IEEE words, [`Compact64`] and [`DotNetDecimal`] are their raw bits in
/// big-endian order. Other decimals share the layout read by [`Header`].
pub(crate) trait Binary: Sized {
    /// Write a single byte string.
    fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error>;

    /// Read a byte string without rounding.
    fn read(bytes: &[u8]) -> Result<Self, ConversionError>;
}

/// Low bits of the first byte, counting the exponent bytes.
const LENGTH: u8 = 0x0f;
/// Position of the two-bit number class.
const KIND: u32 = 4;
/// Must be zero.
const RESERVED: u8 = 0x40;
/// Sign, including the sign of zero and NaN.
const SIGN: u8 = 0x80;
/// Width of the widest fixed-point coefficient.
const COEFFICIENT: usize = 32;

/// Everything ahead of the coefficient. The first byte holds the exponent
/// length, class and sign. A two's-complement exponent follows. The rest
/// of the payload is the coefficient or NaN diagnostic. Both integers are
/// big-endian without redundant leading bytes, so zero has no bytes at all.
#[derive(Clone, Copy, Debug)]
struct Header {
    /// Sign bit.
    neg: bool,
    /// Number class.
    kind: Kind,
    /// Power of ten, zero for special values.
    exp: i64,
}

impl Header {
    /// Write the prefix and return the unused part of the buffer.
    fn write(self, out: &mut [u8]) -> Option<&mut [u8]> {
        let bytes = self.exp.to_be_bytes();
        let exp = signed_tail(&bytes);
        let (first, rest) = out.split_first_mut()?;
        *first = exp.len() as u8 | (self.kind as u8) << KIND | if self.neg { SIGN } else { 0 };
        let (dst, rest) = rest.split_at_mut_checked(exp.len())?;
        dst.copy_from_slice(exp);
        Some(rest)
    }

    /// Split a payload into its prefix and coefficient bytes. Reject every
    /// redundant spelling so that equal representations have equal bytes.
    fn read(bytes: &[u8]) -> Result<(Self, &[u8]), ConversionError> {
        let (&first, rest) = bytes.split_first().ok_or(ConversionError::Invalid)?;
        let (src, coefficient) = rest
            .split_at_checked(usize::from(first & LENGTH))
            .ok_or(ConversionError::Invalid)?;
        let neg = first & SIGN != 0;
        let kind = match (first >> KIND) & 3 {
            0 => Kind::Finite,
            1 => Kind::Infinite,
            2 => Kind::Quiet,
            _ => Kind::Signaling,
        };
        let fill = match src.first() {
            Some(0x80..) => 0xff,
            _ => 0,
        };
        let mut wide = [fill; size_of::<i64>()];
        wide.iter_mut()
            .rev()
            .zip(src.iter().rev())
            .for_each(|(dst, &src)| *dst = src);
        if first & RESERVED != 0
            || src.len() > wide.len()
            || signed_tail(&wide).len() != src.len()
            || coefficient.first() == Some(&0)
            || kind != Kind::Finite && !src.is_empty()
            || kind == Kind::Infinite && !coefficient.is_empty()
        {
            return Err(ConversionError::Invalid);
        }
        let exp = i64::from_be_bytes(wide);
        Ok((Self { neg, kind, exp }, coefficient))
    }
}

/// Drop leading bytes that only repeat the sign.
fn signed_tail(mut bytes: &[u8]) -> &[u8] {
    while let [first, rest @ ..] = bytes {
        let next = rest.first().is_some_and(|b| b & 0x80 != 0);
        if (*first, next) != (0, false) && (*first, next) != (0xff, true) {
            break;
        }
        bytes = rest;
    }
    bytes
}

/// Drop leading zero bytes.
const fn unsigned_tail(mut bytes: &[u8]) -> &[u8] {
    while let [0, rest @ ..] = bytes {
        bytes = rest;
    }
    bytes
}

/// Serialize a finite coefficient of at most 256 bits.
fn write_value<S: Serializer>(x: Value, s: S) -> Result<S::Ok, S::Error> {
    let [a, b, c, d, ..] = x.m.into_limbs();
    let magnitude = ruint::aliases::U256::from_limbs([a, b, c, d]).to_be_bytes::<COEFFICIENT>();
    let magnitude = unsigned_tail(&magnitude);
    let header = Header {
        neg: x.neg,
        kind: Kind::Finite,
        exp: x.e,
    };
    let mut buf = [0; 1 + size_of::<i64>() + COEFFICIENT];
    let size = buf.len();
    let unused = header
        .write(&mut buf)
        .and_then(|rest| rest.split_at_mut_checked(magnitude.len()))
        .map(|(dst, unused)| {
            dst.copy_from_slice(magnitude);
            unused.len()
        });
    let bytes = unused.and_then(|n| buf.get(..size - n));
    s.serialize_bytes(bytes.ok_or_else(|| serde::ser::Error::custom(ConversionError::Range))?)
}

/// Read a finite number. No fixed-point type has a scale outside `i32`, and
/// the bound keeps the later scale arithmetic far from overflow.
fn read_value(bytes: &[u8]) -> Result<Value, ConversionError> {
    let (header, coefficient) = Header::read(bytes)?;
    if header.kind != Kind::Finite {
        return Err(ConversionError::NonFinite);
    }
    if coefficient.len() > COEFFICIENT || header.exp.unsigned_abs() > 1 << 31 {
        return Err(ConversionError::Range);
    }
    let m = Wide::try_from_be_slice(coefficient).ok_or(ConversionError::Range)?;
    Ok(Value::new(header.neg, m, header.exp))
}

/// Accepts either representation. Buffered input, such as a flattened or
/// untagged field, claims to be human-readable whatever format it came from.
#[derive(Debug)]
struct DecimalVisitor<T>(PhantomData<T>);

impl<'de, T: FromStr + Binary> de::Visitor<'de> for DecimalVisitor<T>
where
    T::Err: fmt::Display,
{
    type Value = T;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a numeric string or byte string")
    }

    fn visit_str<E: de::Error>(self, s: &str) -> Result<T, E> {
        s.parse().map_err(E::custom)
    }

    fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<T, E> {
        T::read(bytes).map_err(E::custom)
    }
}

/// Ask for the representation that the matching serializer writes.
fn deserialize<'de, D: Deserializer<'de>, V: de::Visitor<'de>>(
    d: D,
    visitor: V,
) -> Result<V::Value, D::Error> {
    if d.is_human_readable() {
        d.deserialize_str(visitor)
    } else {
        d.deserialize_bytes(visitor)
    }
}

/// Raw interchange bits, including redundant encodings.
macro_rules! raw_bits {
    ($($ty:ident),+) => {
        $(
            impl Binary for $ty {
                fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                    s.serialize_bytes(&self.to_be_bytes())
                }

                fn read(bytes: &[u8]) -> Result<Self, ConversionError> {
                    bytes
                        .try_into()
                        .map(Self::from_be_bytes)
                        .map_err(|_| ConversionError::Invalid)
                }
            }
        )+
    };
}

raw_bits!(
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
);

impl Binary for Compact64 {
    fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_bytes(&self.to_bits().to_be_bytes())
    }

    fn read(bytes: &[u8]) -> Result<Self, ConversionError> {
        let bytes = bytes.try_into().map_err(|_| ConversionError::Invalid)?;
        Ok(Self::from_bits(u64::from_be_bytes(bytes)))
    }
}

impl Binary for DotNetDecimal {
    fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let [low, mid, high, flags] = self.to_bits().map(u128::from);
        s.serialize_bytes(&(flags << 96 | high << 64 | mid << 32 | low).to_be_bytes())
    }

    fn read(bytes: &[u8]) -> Result<Self, ConversionError> {
        let bytes = bytes.try_into().map_err(|_| ConversionError::Invalid)?;
        let n = u128::from_be_bytes(bytes);
        Self::from_bits([0, 32, 64, 96].map(|shift| (n >> shift) as u32))
    }
}

/// Carry the scale even if it is part of the type. A reader that declares
/// another scale then converts exactly or fails instead of misreading
/// the coefficient.
macro_rules! scaled {
    ($ty:ident $(<$($s:ident),+>)? $(where $prec:ident)? $(,$expand:ident)?) => {
        impl$(<$(const $s: i16),+>)? Binary for $ty$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn write<T: Serializer>(&self, s: T) -> Result<T::Ok, T::Error> {
                write_value(self.fields()$(.$expand())?, s)
            }

            fn read(bytes: &[u8]) -> Result<Self, ConversionError> {
                Self::fit(read_value(bytes)?, None)
            }
        }
    };
}

scaled!(Fixed32<S>, wide);
scaled!(Fixed64<S>, wide);
scaled!(Fixed96<S>, wide);
scaled!(Fixed128<S>, wide);
scaled!(Fixed256<S>);
scaled!(Numeric<P,S> where P);
scaled!(Scaled96, wide);
scaled!(Scaled128, wide);
scaled!(Scaled256);

/// A decimal digit takes log2(10) < 3.3219281 bits. Round up to whole
/// bytes and do the multiplication in u64 even on 32-bit targets.
#[cfg(feature = "alloc")]
const DECIMAL_BYTES: usize =
    (crate::MAX_PRECISION as u64 * 33_219_281).div_ceil(80_000_000) as usize;

#[cfg(feature = "alloc")]
impl Binary for Decimal {
    fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        if self.precision() > crate::MAX_PRECISION {
            return Err(serde::ser::Error::custom(ConversionError::Range));
        }
        let header = Header {
            neg: self.neg,
            kind: self.kind,
            exp: self.exp,
        };
        let coefficient = self.coeff.big().to_bytes_be();
        let coefficient = unsigned_tail(&coefficient);
        let mut prefix = [0; 1 + size_of::<i64>()];
        let size = prefix.len();
        let unused = header.write(&mut prefix).map_or(0, |rest| rest.len());
        let mut out = Vec::with_capacity(size - unused + coefficient.len());
        out.extend(prefix.iter().take(size - unused));
        out.extend_from_slice(coefficient);
        s.serialize_bytes(&out)
    }

    fn read(bytes: &[u8]) -> Result<Self, ConversionError> {
        let (header, coefficient) = Header::read(bytes)?;
        // Check the borrowed slice before allocating a binary integer or
        // converting it to decimal limbs. This also covers NaN diagnostics.
        if coefficient.len() > DECIMAL_BYTES {
            return Err(ConversionError::Range);
        }
        Self::check_exponent(header.exp)?;
        let x = Self {
            neg: header.neg,
            kind: header.kind,
            exp: header.exp,
            coeff: crate::BigUint::from_bytes_be(coefficient).into(),
        };
        // The last allowed byte can encode a few extra decimal digits.
        if x.precision() > crate::MAX_PRECISION {
            return Err(ConversionError::Range);
        }
        Ok(x)
    }
}

/// Choose between text and bytes in the same way for every type.
macro_rules! decimal {
    ($ty:ident $(<$($s:ident),+>)? $(where $prec:ident)?) => {
        impl$(<$(const $s: i16),+>)? Serialize for $ty$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn serialize<T: Serializer>(&self, s: T) -> Result<T::Ok, T::Error> {
                if s.is_human_readable() {
                    s.collect_str(self)
                } else {
                    self.write(s)
                }
            }
        }

        impl<'de $( $(, const $s: i16)+ )?> Deserialize<'de> for $ty$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
                deserialize(d, DecimalVisitor(PhantomData))
            }
        }
    };
}

decimal!(Bid32);
decimal!(Bid64);
decimal!(Bid96);
decimal!(Bid128);
decimal!(Dpd32);
decimal!(Dpd64);
decimal!(Dpd96);
decimal!(Dpd128);
decimal!(Fixed32<S>);
decimal!(Scaled96);
decimal!(Scaled128);
decimal!(Compact64);
decimal!(Scaled256);
decimal!(Fixed64<S>);
decimal!(Fixed96<S>);
decimal!(Fixed128<S>);
decimal!(Fixed256<S>);
decimal!(Numeric<P,S> where P);
decimal!(DotNetDecimal);
#[cfg(feature = "alloc")]
use crate::{Decimal, Rational};
#[cfg(feature = "alloc")]
decimal!(Decimal);
decimal!(Rational32);
decimal!(Rational64);
decimal!(Rational128);
decimal!(Rational256);
#[cfg(feature = "alloc")]
decimal!(Rational);

/// Use `#[serde(deserialize_with = "numkit::deserialize_exact")]` on
/// a BID or DPD field to reject loss of numerical precision. The default
/// deserializer rounds strings to nearest, ties to even. Formats that are not
/// human-readable carry the raw bits, which never round.
///
/// # Errors
///
/// Rejects malformed strings, overflow and inexact results.
pub fn deserialize_exact<'de, D: Deserializer<'de>, T: crate::DecimalInterchange>(
    d: D,
) -> Result<T, D::Error> {
    /// Borrow the input from the deserializer for the duration of parsing.
    struct Exact<T>(PhantomData<T>);

    impl<'de, T: crate::DecimalInterchange> de::Visitor<'de> for Exact<T> {
        type Value = T;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an exactly representable decimal string or its raw bits")
        }

        fn visit_str<E: de::Error>(self, s: &str) -> Result<T, E> {
            T::parse_exact(s).map_err(E::custom)
        }

        fn visit_bytes<E: de::Error>(self, bytes: &[u8]) -> Result<T, E> {
            bytes
                .try_into()
                .map(T::from_be_bytes)
                .map_err(|_| E::custom(ConversionError::Invalid))
        }
    }
    deserialize(d, Exact(PhantomData))
}

decimal!(Bid256);
decimal!(Dpd256);
