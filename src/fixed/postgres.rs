//! PostgreSQL binary NUMERIC payloads. The header and digits correspond
//! to numeric_send in src/backend/utils/adt/numeric.c. No type OID,
//! length prefix or NULL marker is part of this payload.

use super::{
    Compact64, DotNetDecimal, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
};
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, ConversionError, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256,
    Kind,
    bounded::{Value, Wide, digits, ten},
};

/// Exact interchange with PostgreSQL binary NUMERIC fields.
///
/// The IEEE types also map NaN and both infinities. PostgreSQL has a single
/// NaN, so its sign, signaling state and payload are lost. Servers before
/// version 14 reject infinities. All other types are finite.
///
/// PostgreSQL normalizes negative zero and represents integer powers of ten
/// with display scale zero. A runtime scale is preserved when it fits.
/// The driver supplies the type OID, framing and null handling separately.
///
/// ```
/// use decimal::{Fixed64, PostgresNumeric};
/// let value = Fixed64::<2>::from_raw(-12345);
/// let mut buffer = [0; 48];
/// let bytes = value.write_pg_numeric(&mut buffer)?;
/// assert_eq!(Fixed64::<2>::from_pg_numeric(bytes)?, value);
/// # Ok::<(), decimal::ConversionError>(())
/// ```
pub trait PostgresNumeric: Sized {
    /// Encode into a caller buffer and return the initialized prefix.
    /// 48 bytes suffice for every type that implements this trait.
    ///
    /// # Errors
    ///
    /// Returns a range error without writing if the buffer is too small
    /// or PostgreSQL cannot represent the weight or display scale.
    fn write_pg_numeric(self, out: &mut [u8]) -> Result<&[u8], ConversionError>;

    /// Decode a canonical binary field without rounding.
    ///
    /// # Errors
    ///
    /// Rejects malformed input, inexact conversions, overflow and values that
    /// the type does not support, such as NaN in a fixed-point type.
    fn from_pg_numeric(bytes: &[u8]) -> Result<Self, ConversionError>;
}

/// Four groups of base-10000 digits, the most that fit a word.
const FOUR: u64 = 10_000_000_000_000_000;

/// Pass on the four groups of a word below [`FOUR`], lowest first.
#[inline]
fn four(
    mut word: u64,
    put: &mut impl FnMut(u16) -> Result<(), ConversionError>,
) -> Result<(), ConversionError> {
    for _ in 0..4 {
        put((word % 10000) as u16)?;
        word /= 10000;
    }
    Ok(())
}

/// A 77-digit magnitude can gain at most three zeros during alignment.
/// Build groups least-significant first, skipping low zero groups.
fn encode(x: Value, out: &mut [u8]) -> Result<&[u8], ConversionError> {
    let scale = (-x.e).max(0);
    if scale > 0x3fff {
        return Err(ConversionError::Range);
    }
    let mut m = x.m * ten(x.e.rem_euclid(4) as usize);
    let mut weight = if m.is_zero() {
        0
    } else {
        x.e.div_euclid(4) - 1
    };
    let sign = if x.neg && !m.is_zero() { 0x4000u16 } else { 0 };
    let mut groups = [0u16; 20];
    let mut n = 0usize;
    let mut put = |r: u16| {
        weight += 1;
        if n > 0 || r != 0 {
            *groups.get_mut(n).ok_or(ConversionError::Range)? = r;
            n += 1;
        }
        Ok(())
    };
    // Peel off four groups at a time, so that only one division per word
    // of the text is wide.
    while m.bit_len() > 128 {
        let (q, r) = m.div_rem(Wide::from(FOUR));
        four(r.wrapping_to(), &mut put)?;
        m = q;
    }
    let mut rest: u128 = m.wrapping_to();
    while rest > u128::from(u64::MAX) {
        four((rest % u128::from(FOUR)) as u64, &mut put)?;
        rest /= u128::from(FOUR);
    }
    let mut rest = rest as u64;
    while rest != 0 {
        put((rest % 10000) as u16)?;
        rest /= 10000;
    }
    let weight = i16::try_from(weight).map_err(|_| ConversionError::Range)?;
    let header = [n as u16, weight as u16, sign, scale as u16];
    let buf = out.get_mut(..8 + 2 * n).ok_or(ConversionError::Range)?;
    let words = header
        .into_iter()
        .chain(groups.iter().take(n).rev().copied());
    for (dst, word) in buf.as_chunks_mut::<2>().0.iter_mut().zip(words) {
        *dst = word.to_be_bytes();
    }
    Ok(buf)
}

/// Sign words of the values that have no digits.
const NAN: u16 = 0xc000;
/// Positive infinity, since PostgreSQL 14.
const INFINITY: u16 = 0xd000;
/// Negative infinity, since PostgreSQL 14.
const NEG_INFINITY: u16 = 0xf000;

/// Encode a value without digits. The server reports infinities with a
/// display scale of 32 and accepts any valid scale on input.
fn encode_special(kind: Kind, neg: bool, out: &mut [u8]) -> Result<&[u8], ConversionError> {
    let (sign, scale) = match kind {
        Kind::Infinite if neg => (NEG_INFINITY, 32u16),
        Kind::Infinite => (INFINITY, 32),
        _ => (NAN, 0),
    };
    let buf = out.get_mut(..8).ok_or(ConversionError::Range)?;
    buf.copy_from_slice(&(u64::from(sign) << 16 | u64::from(scale)).to_be_bytes());
    Ok(buf)
}

/// Recognize the encodings that [`Field::parse`] rejects as nonfinite. Like
/// the server, ignore the weight and leave a scale out of range as invalid.
const fn decode_special(bytes: &[u8]) -> Option<(Kind, bool)> {
    let [0, 0, _, _, sh, sl, 0..=0x3f, _] = bytes else {
        return None;
    };
    match u16::from_be_bytes([*sh, *sl]) {
        NAN => Some((Kind::Quiet, false)),
        INFINITY => Some((Kind::Infinite, false)),
        NEG_INFINITY => Some((Kind::Infinite, true)),
        _ => None,
    }
}

/// A validated finite field that still borrows its base-10000 digits.
struct Field<'a> {
    /// Sign, never set for zero.
    neg: bool,
    /// Decimal exponent of the last group.
    exp: i64,
    /// Digits after the decimal point.
    scale: i64,
    /// Big-endian groups without outside zeros, empty for zero.
    groups: &'a [[u8; 2]],
}

impl<'a> Field<'a> {
    /// Canonical PostgreSQL output has no outside zero groups.
    fn parse(bytes: &'a [u8]) -> Result<Self, ConversionError> {
        let [nh, nl, wh, wl, sh, sl, dh, dl, body @ ..] = bytes else {
            return Err(ConversionError::Invalid);
        };
        let n = usize::from(u16::from_be_bytes([*nh, *nl]));
        let weight = i64::from(i16::from_be_bytes([*wh, *wl]));
        let scale = i64::from(u16::from_be_bytes([*dh, *dl]));
        if n.checked_mul(2) != Some(body.len()) || scale > 0x3fff {
            return Err(ConversionError::Invalid);
        }
        let neg = match u16::from_be_bytes([*sh, *sl]) {
            0 => false,
            0x4000 => true,
            NAN | INFINITY | NEG_INFINITY if n == 0 => return Err(ConversionError::NonFinite),
            _ => return Err(ConversionError::Invalid),
        };
        let field = Self {
            neg,
            exp: 4 * (weight + 1 - n as i64),
            scale,
            groups: body.as_chunks::<2>().0,
        };
        let outside = |group: Option<&[u8; 2]>| group == Some(&[0; 2]);
        if n == 0 && (neg || weight != 0)
            || outside(field.groups.first())
            || outside(field.groups.last())
            || field.digits().any(|d| d >= 10000)
        {
            return Err(ConversionError::Invalid);
        }
        Ok(field)
    }

    /// Base-10000 digits, most significant first.
    fn digits(&self) -> impl Iterator<Item = u16> {
        self.groups.iter().map(|&group| u16::from_be_bytes(group))
    }
}

/// More than 20 groups cannot fit a 77-digit coefficient.
fn decode(bytes: &[u8]) -> Result<Value, ConversionError> {
    let field = Field::parse(bytes)?;
    let scale = field.scale;
    if field.groups.is_empty() {
        return Ok(Value::new(false, Wide::ZERO, -scale));
    }
    if field.groups.len() > 20 {
        return Err(ConversionError::Range);
    }
    let m = field.digits().fold(Wide::ZERO, |m, digit| {
        m * Wide::from(10000) + Wide::from(digit)
    });
    let mut v = Value::new(field.neg, m, field.exp);
    let shift = v.e + scale;
    if shift < 0 {
        // The final nonzero group may have one to three padding zeros.
        if shift < -3 {
            return Err(ConversionError::Invalid);
        }
        v.strip(-shift);
        if v.e != -scale {
            return Err(ConversionError::Invalid);
        }
    } else {
        // Preserve display zeros up to the widest signed coefficient.
        let pad = shift.min((77 - digits(m)).max(0));
        v.m *= ten(pad as usize);
        v.e -= pad;
    }
    Ok(v)
}

/// Keep the fixed-point types on their existing exact narrowing paths.
macro_rules! codec {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)? $(,$expand:ident)?) => {
        impl$(<$(const $s: i16),+>)? PostgresNumeric for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn write_pg_numeric(self, out: &mut [u8]) -> Result<&[u8], ConversionError> {
                encode(self.fields()$(.$expand())?, out)
            }

            fn from_pg_numeric(bytes: &[u8]) -> Result<Self, ConversionError> {
                Self::fit(decode(bytes)?, None)
            }
        }
    };
}
codec!(Fixed32<S>, wide);
codec!(Fixed64<S>, wide);
codec!(Fixed96<S>, wide);
codec!(Fixed128<S>, wide);
codec!(Fixed256<S>);
codec!(Numeric<P,S> where P);
codec!(Scaled96, wide);
codec!(Scaled128, wide);
codec!(Compact64, wide);
codec!(Scaled256);
codec!(DotNetDecimal, wide);

/// The coefficient takes the same path as the fixed-point types. Conversion
/// can drop display zeros beyond the precision, but no other digits.
macro_rules! ieee {
    ($($t:ident),+) => {
        $(
            impl PostgresNumeric for $t {
                fn write_pg_numeric(self, out: &mut [u8]) -> Result<&[u8], ConversionError> {
                    let x = self.fields();
                    match x.kind {
                        Kind::Finite => encode(x.wide(), out),
                        kind => encode_special(kind, x.neg, out),
                    }
                }

                fn from_pg_numeric(bytes: &[u8]) -> Result<Self, ConversionError> {
                    match decode_special(bytes) {
                        Some((Kind::Infinite, neg)) => Ok(Self::INFINITY.with_sign(neg)),
                        Some(_) => Ok(Self::NAN),
                        None => Self::exact_finite(decode(bytes)?),
                    }
                }
            }
        )+
    };
}
ieee!(
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
);

/// Arbitrary precision needs a buffer sized by the value.
#[cfg(feature = "alloc")]
mod unbounded {
    use alloc::vec::Vec;

    use super::{ConversionError, Field, Kind, decode_special, encode_special};
    use crate::{Coeff, Decimal, Small, coeff::from_digits};

    /// Integral digits supported by PostgreSQL.
    const INTEGRAL: i64 = 131_072;

    impl Decimal {
        /// Encode a PostgreSQL binary NUMERIC field without rounding.
        ///
        /// The mapping follows [`crate::PostgresNumeric`]. Use
        /// [`Self::postgres_text`] to round an excess scale.
        ///
        /// ```
        /// use decimal::Decimal;
        /// let x: Decimal = "-123.4500".parse()?;
        /// let field = x.to_pg_numeric()?;
        /// assert_eq!(field, [0, 2, 0, 0, 0x40, 0, 0, 4, 0, 123, 0x11, 0x94]);
        /// assert_eq!(Decimal::from_pg_numeric(&field)?.to_string(), "-123.4500");
        /// # Ok::<(), Box<dyn std::error::Error>>(())
        /// ```
        ///
        /// # Errors
        ///
        /// Returns [`ConversionError::Range`] beyond 131,072 integral digits
        /// or 16,383 fractional places.
        pub fn to_pg_numeric(&self) -> Result<Vec<u8>, ConversionError> {
            if !self.is_finite() {
                let mut out = [0; 8];
                return encode_special(self.kind, self.neg, &mut out).map(<[u8]>::to_vec);
            }
            let scale = (-self.exp).max(0);
            if scale > 0x3fff || !self.is_zero() && self.adjusted() >= INTEGRAL {
                return Err(ConversionError::Range);
            }
            // Align the decimal point with a group boundary at both ends.
            let mut digits = Vec::new();
            let mut weight = 0;
            if !self.is_zero() {
                let coefficient = self.coeff.decimal_digits();
                let right = self.exp.rem_euclid(4) as usize;
                let left = (coefficient.len() + right).wrapping_neg() % 4;
                digits.resize(left, 0);
                digits.extend(coefficient);
                digits.resize(digits.len() + right, 0);
                weight = self.exp.div_euclid(4) + (digits.len() / 4) as i64 - 1;
            }
            let mut groups: Vec<u16> = digits
                .as_chunks::<4>()
                .0
                .iter()
                .map(|group| group.iter().fold(0, |n, &d| n * 10 + u16::from(d)))
                .collect();
            while groups.last() == Some(&0) {
                groups.pop();
            }
            let weight = i16::try_from(weight).map_err(|_| ConversionError::Range)?;
            let n = u16::try_from(groups.len()).map_err(|_| ConversionError::Range)?;
            let sign = if self.neg && n != 0 { 0x4000 } else { 0 };
            Ok([n, weight as u16, sign, scale as u16]
                .into_iter()
                .chain(groups)
                .flat_map(u16::to_be_bytes)
                .collect())
        }

        /// Decode a PostgreSQL binary NUMERIC field, preserving its display
        /// scale.
        ///
        /// # Errors
        ///
        /// Returns [`ConversionError::Invalid`] for malformed input.
        pub fn from_pg_numeric(bytes: &[u8]) -> Result<Self, ConversionError> {
            match decode_special(bytes) {
                Some((Kind::Infinite, neg)) => return Ok(Self::INFINITY.with_sign(neg)),
                Some(_) => return Ok(Self::NAN),
                None => {}
            }
            let field = Field::parse(bytes)?;
            let mut digits: Vec<u8> = field
                .digits()
                .flat_map(|n| [n / 1000, n / 100 % 10, n / 10 % 10, n % 10])
                .map(|d| d as u8)
                .collect();
            let mut zeros = 0;
            if !digits.is_empty() {
                // Both terms are bounded by the 16-bit header fields.
                let size = digits.len() as i64 + field.exp + field.scale;
                let size = usize::try_from(size).map_err(|_| ConversionError::Invalid)?;
                // The final group can hold up to three zeros past the scale.
                if digits.iter().skip(size).any(|&d| d != 0) {
                    return Err(ConversionError::Invalid);
                }
                zeros = size.saturating_sub(digits.len());
                digits.truncate(size);
            }
            // A short field can ask for 147,455 digits. Append the zeros to
            // the coefficient instead of converting them.
            let m: Coeff = from_digits(&digits).unwrap_or(Small(0));
            Ok(Self::raw(field.neg, m.scale(zeros), -field.scale))
        }
    }
}
