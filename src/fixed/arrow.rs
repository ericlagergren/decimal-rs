//! Fixed-size scalar payloads with a schema-supplied precision and scale.
//! See <https://github.com/apache/arrow/blob/main/format/Schema.fbs>.
use ruint::aliases::U256;

use super::Scaled256;
use crate::{
    ConversionError, DecimalConvert, DecimalOperand,
    bounded::{Wide, ten},
};

/// Byte order declared by an Arrow schema.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ByteOrder {
    /// Least significant byte first.
    Little,
    /// Most significant byte first.
    Big,
}

/// Decimal32, Decimal64, Decimal128 or Decimal256 column metadata.
/// Supply one payload per non-null cell. The caller handles validity
/// bitmaps, alignment, transport and schema serialization.
///
/// ```
/// use decimal::{ArrowDecimal,ByteOrder,Fixed64};
/// let column=ArrowDecimal::new(4,9,2,ByteOrder::Little)?;
/// let mut bytes=[0;4];
/// column.write(&Fixed64::<2>::from_raw(-125), &mut bytes)?;
/// assert_eq!(bytes, (-125i32).to_le_bytes());
/// # Ok::<(),decimal::ConversionError>(())
/// ```
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct ArrowDecimal {
    /// Declared decimal digits.
    precision: u8,
    /// Runtime signed decimal places.
    scale: i32,
    /// Physical byte width.
    width: u8,
    /// Schema byte order.
    order: ByteOrder,
}

impl ArrowDecimal {
    /// Validate a column once for repeated scalar reads and writes.
    ///
    /// # Errors
    ///
    /// Rejects invalid widths and precision exceeding the signed storage.
    pub fn new(
        width: u8,
        precision: u8,
        scale: i32,
        order: ByteOrder,
    ) -> Result<Self, ConversionError> {
        if !matches!(width, 4 | 8 | 16 | 32) {
            return Err(ConversionError::Invalid);
        }
        validate(width, precision)?;
        Ok(Self {
            width,
            precision,
            scale,
            order,
        })
    }
    /// Write a single exact coefficient, leaving the destination untouched on error.
    ///
    /// # Errors
    ///
    /// Rejects a length mismatch, nonfinite value, inexact rescaling or overflow.
    pub fn write(self, value: &impl DecimalOperand, out: &mut [u8]) -> Result<(), ConversionError> {
        if out.len() != usize::from(self.width) {
            return Err(ConversionError::Invalid);
        }
        let x = coefficient(value, self.precision, self.scale)?;
        write_signed(x, self.order, out)
    }
    /// Read a single signed coefficient at the column scale.
    ///
    /// # Errors
    ///
    /// Rejects a length mismatch or coefficient outside the declared precision.
    pub fn read(self, bytes: &[u8]) -> Result<Scaled256, ConversionError> {
        if bytes.len() != usize::from(self.width) {
            return Err(ConversionError::Invalid);
        }
        read_signed(bytes, self.order, self.precision, self.scale)
    }
}

/// Every P-digit coefficient must fit in the signed field.
pub(super) fn validate(width: u8, p: u8) -> Result<(), ConversionError> {
    if !(1..=32).contains(&width)
        || !(1..=76).contains(&p)
        || ten(usize::from(p)) > Wide::ONE << (usize::from(width) * 8 - 1)
    {
        Err(ConversionError::Invalid)
    } else {
        Ok(())
    }
}

/// Apply the decimal bound before narrowing to the physical field.
fn check(x: Scaled256, p: u8) -> Result<Scaled256, ConversionError> {
    if x.fields().m >= ten(usize::from(p)) {
        Err(ConversionError::Range)
    } else {
        Ok(x)
    }
}

/// Reject implicit rounding at the schema boundary.
pub(super) fn coefficient(
    value: &impl DecimalOperand,
    p: u8,
    s: i32,
) -> Result<Scaled256, ConversionError> {
    check(Scaled256::try_from_exact(value)?.rescale_exact(s)?, p)
}

/// Emit the low bytes of a coefficient already validated against the schema.
pub(super) fn write_signed(
    x: Scaled256,
    order: ByteOrder,
    out: &mut [u8],
) -> Result<(), ConversionError> {
    let bytes = U256::from_limbs(x.raw()).to_le_bytes::<32>();
    out.copy_from_slice(bytes.get(..out.len()).ok_or(ConversionError::Invalid)?);
    if order == ByteOrder::Big {
        out.reverse()
    }
    Ok(())
}

/// Recover all high sign bits before testing the decimal precision.
pub(super) fn read_signed(
    bytes: &[u8],
    order: ByteOrder,
    p: u8,
    scale: i32,
) -> Result<Scaled256, ConversionError> {
    let high = match order {
        ByteOrder::Big => bytes.first(),
        ByteOrder::Little => bytes.last(),
    }
    .ok_or(ConversionError::Invalid)?;
    let mut buf = [((*high as i8) >> 7) as u8; 32];
    let low = buf.get_mut(..bytes.len()).ok_or(ConversionError::Invalid)?;
    low.copy_from_slice(bytes);
    if order == ByteOrder::Big {
        low.reverse()
    }
    check(
        Scaled256::new(U256::from_le_bytes(buf).into_limbs(), scale),
        p,
    )
}
