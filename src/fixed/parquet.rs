//! Parquet DECIMAL scalar payloads.
//! See <https://parquet.apache.org/docs/file-format/types/logicaltypes/#decimal>.
use super::{
    ByteOrder::{Big, Little},
    Scaled256,
    arrow::{coefficient, read_signed, validate, write_signed},
};
use crate::{ConversionError, DecimalOperand, bounded::Wide};

/// Physical representation of a Parquet DECIMAL.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ParquetStorage {
    /// Little-endian PLAIN INT32.
    Int32,
    /// Little-endian PLAIN INT64.
    Int64,
    /// Big-endian FIXED_LEN_BYTE_ARRAY of the specified width.
    Fixed(u8),
    /// Big-endian BYTE_ARRAY with minimal signed width. The caller
    /// handles the length prefix.
    Bytes,
}

/// Validated Parquet schema for an individual uncompressed decimal payload.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct ParquetDecimal {
    /// Physical encoding.
    storage: ParquetStorage,
    /// Declared digit count.
    precision: u8,
    /// Nonnegative decimal scale.
    scale: u8,
}

impl ParquetStorage {
    /// A variable-width payload has no predetermined length.
    const fn width(self) -> Option<u8> {
        match self {
            Self::Int32 => Some(4),
            Self::Int64 => Some(8),
            Self::Fixed(w) => Some(w),
            Self::Bytes => None,
        }
    }
    /// PLAIN integers and signed byte arrays have different orders.
    const fn order(self) -> super::ByteOrder {
        match self {
            Self::Int32 | Self::Int64 => Little,
            Self::Fixed(_) | Self::Bytes => Big,
        }
    }
}

impl ParquetDecimal {
    /// Validate the declared scale and storage. This implementation
    /// accepts up to 76 decimal digits and 32 physical bytes.
    ///
    /// # Errors
    ///
    /// Rejects invalid combinations and unsupported widths.
    pub fn new(storage: ParquetStorage, precision: u8, scale: u8) -> Result<Self, ConversionError> {
        validate(storage.width().unwrap_or(32), precision)?;
        if scale > precision {
            return Err(ConversionError::Invalid);
        }
        Ok(Self {
            storage,
            precision,
            scale,
        })
    }

    /// Write one scalar to the start of the buffer, returning only the bytes written.
    ///
    /// # Errors
    ///
    /// Rejects short buffers, overflow, nonfinite inputs and inexact rescaling.
    pub fn write<'a>(
        self,
        value: &impl DecimalOperand,
        out: &'a mut [u8],
    ) -> Result<&'a [u8], ConversionError> {
        let x = coefficient(value, self.precision, i32::from(self.scale))?;
        let width = match self.storage.width() {
            Some(w) => usize::from(w),
            None => {
                let m = x.fields().m;
                // For negative n the significant bits below the sign are those of !n.
                let lower = if x.is_sign_negative() {
                    m - Wide::ONE
                } else {
                    m
                };
                (lower.bit_len() + 1).div_ceil(8)
            }
        };
        let bytes = out.get_mut(..width).ok_or(ConversionError::Invalid)?;
        write_signed(x, self.storage.order(), bytes)?;
        Ok(bytes)
    }

    /// Decode one payload with the declared scale and precision.
    ///
    /// # Errors
    ///
    /// Rejects invalid lengths and overflow. Variable-width fields
    /// may have redundant sign bytes up to the supported width.
    pub fn read(self, bytes: &[u8]) -> Result<Scaled256, ConversionError> {
        if self
            .storage
            .width()
            .is_some_and(|w| bytes.len() != usize::from(w))
        {
            return Err(ConversionError::Invalid);
        }
        read_signed(
            bytes,
            self.storage.order(),
            self.precision,
            i32::from(self.scale),
        )
    }
}
