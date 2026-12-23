//! PostgreSQL binary NUMERIC payloads. The header and digits correspond
//! to numeric_send in src/backend/utils/adt/numeric.c. No type OID,
//! length prefix or NULL marker is part of this payload.

use super::{
    Compact64, DotNetDecimal, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
};
use crate::{
    ConversionError,
    bounded::{Value, Wide, digits, ten},
};

/// Exact interchange with PostgreSQL binary NUMERIC fields.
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
    /// 48 bytes suffice for every supported fixed-point coefficient.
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
    /// Rejects malformed input, nonfinite values, inexact conversions and overflow.
    fn from_pg_numeric(bytes: &[u8]) -> Result<Self, ConversionError>;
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
    let radix = Wide::from(10000);
    while !m.is_zero() {
        let (q, r) = m.div_rem(radix);
        weight += 1;
        if n > 0 || !r.is_zero() {
            *groups.get_mut(n).ok_or(ConversionError::Range)? = r.wrapping_to();
            n += 1;
        }
        m = q;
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

/// Validate before expansion. Canonical PostgreSQL output has no outside
/// zero groups. More than 20 such groups cannot fit a 77-digit coefficient.
fn decode(bytes: &[u8]) -> Result<Value, ConversionError> {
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
        0xc000 | 0xd000 | 0xf000 if n == 0 => return Err(ConversionError::NonFinite),
        _ => return Err(ConversionError::Invalid),
    };
    if n == 0 {
        if neg || weight != 0 {
            return Err(ConversionError::Invalid);
        }
        return Ok(Value::new(false, Wide::ZERO, -scale));
    }
    if n > 20 {
        return Err(ConversionError::Range);
    }
    let mut m = Wide::ZERO;
    for (i, &chunk) in body.as_chunks::<2>().0.iter().enumerate() {
        let digit = u16::from_be_bytes(chunk);
        if digit >= 10000 || (digit == 0 && (i == 0 || i + 1 == n)) {
            return Err(ConversionError::Invalid);
        }
        m = m * Wide::from(10000) + Wide::from(digit);
    }
    let mut v = Value::new(neg, m, 4 * (weight + 1 - n as i64));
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
