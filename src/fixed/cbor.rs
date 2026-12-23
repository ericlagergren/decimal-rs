//! CBOR decimal fractions, RFC 8949 sections 3.4.3 and 3.4.4.
//! Only definite-length items are supported.
use ConversionError::{Invalid, Range};
use ruint::aliases::U256;

use super::Scaled256;
use crate::{ConversionError, DecimalConvert, DecimalOperand};

/// Encode a finite decimal as a preferred CBOR tag 4 item. The exponent
/// and mantissa are taken from the exact [`Scaled256`] conversion. A zero
/// has no sign. Up to 42 bytes are required.
///
/// # Errors
///
/// Rejects unrepresentable inputs and short buffers without partial writes.
pub fn write_cbor_decimal<'a>(
    x: &impl DecimalOperand,
    out: &'a mut [u8],
) -> Result<&'a [u8], ConversionError> {
    let x = Scaled256::try_from_exact(x)?;
    let mut buf = [0; 42];
    let mut cursor = buf.as_mut_slice();
    put(&mut cursor, &[0xc4, 0x82])?;
    let exponent = -i64::from(x.scale());
    if exponent < 0 {
        head(&mut cursor, 0x20, (!exponent) as u64)?
    } else {
        head(&mut cursor, 0, exponent as u64)?
    }
    let neg = x.is_sign_negative();
    let word = U256::from_limbs(x.raw());
    let arg = if neg { !word } else { word };
    if arg.bit_len() <= 64 {
        head(&mut cursor, if neg { 0x20 } else { 0 }, arg.wrapping_to())?;
    } else {
        put(&mut cursor, &[if neg { 0xc3 } else { 0xc2 }])?;
        let n = arg.bit_len().div_ceil(8);
        head(&mut cursor, 0x40, n as u64)?;
        put(
            &mut cursor,
            arg.to_be_bytes::<32>().get(32 - n..).ok_or(Range)?,
        )?;
    }
    let len = 42 - cursor.len();
    let dst = out.get_mut(..len).ok_or(Invalid)?;
    dst.copy_from_slice(buf.get(..len).ok_or(Range)?);
    Ok(dst)
}

/// Append a fixed slice without unchecked indexing.
fn put(out: &mut &mut [u8], bytes: &[u8]) -> Result<(), ConversionError> {
    let dest = out.split_off_mut(..bytes.len()).ok_or(Range)?;
    dest.copy_from_slice(bytes);
    Ok(())
}

/// Preferred argument width for a CBOR initial byte.
fn head(out: &mut &mut [u8], major: u8, arg: u64) -> Result<(), ConversionError> {
    let (extra, n) = match arg {
        0..=23 => return put(out, &[major | arg as u8]),
        24..=255 => (24, 1),
        256..=65535 => (25, 2),
        65536..=4294967295 => (26, 4),
        _ => (27, 8),
    };
    put(out, &[major | extra])?;
    put(out, arg.to_be_bytes().get(8 - n..).ok_or(Range)?)
}

/// Read a definite-length item header, accepting nonpreferred widths.
fn header(input: &mut &[u8]) -> Result<(u8, u64), ConversionError> {
    let (&byte, rest) = input.split_first().ok_or(Invalid)?;
    let extra = byte & 31;
    if extra > 27 {
        return Err(Invalid);
    }
    let major = byte >> 5;
    if extra < 24 {
        *input = rest;
        return Ok((major, u64::from(extra)));
    }
    let (bytes, rest) = rest
        .split_at_checked(1usize << (extra - 24))
        .ok_or(Invalid)?;
    *input = rest;
    Ok((
        major,
        bytes.iter().fold(0u64, |x, b| (x << 8) | u64::from(*b)),
    ))
}

/// Decode one complete tag 4 decimal fraction. Exponents must fit a
/// signed i32 scale. Bignums may occupy up to 32 bytes.
///
/// # Errors
///
/// Rejects invalid tags, trailing bytes, indefinite lengths and values
/// that exceed the signed coefficient or scale range.
pub fn read_cbor_decimal(mut input: &[u8]) -> Result<Scaled256, ConversionError> {
    if header(&mut input)? != (6, 4) || header(&mut input)? != (4, 2) {
        return Err(Invalid);
    }
    let (major, arg) = header(&mut input)?;
    let s = match major {
        0 => -i128::from(arg),
        1 => i128::from(arg) + 1,
        _ => return Err(Invalid),
    };
    let scale = i32::try_from(s).map_err(|_| Range)?;
    let (major, arg) = header(&mut input)?;
    let (neg, m) = match (major, arg) {
        (0 | 1, n) => (major == 1, U256::from(n)),
        (6, 2 | 3) => {
            let (kind, n) = header(&mut input)?;
            if kind != 2 || n != input.len() as u64 {
                return Err(Invalid);
            }
            if n > 32 {
                return Err(Range);
            }
            let word = U256::try_from_be_slice(input).ok_or(Range)?;
            input = &[];
            (arg == 3, word)
        }
        _ => return Err(Invalid),
    };
    if !input.is_empty() {
        return Err(Invalid);
    }
    if m.bit(255) {
        return Err(Range);
    }
    let raw = if neg { !m } else { m };
    Ok(Scaled256::new(raw.into_limbs(), scale))
}
