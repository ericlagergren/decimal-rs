//! Packed decimal fields, declared `COMP-3` in COBOL and `DECIMAL` in Db2.
use ruint::aliases::U256;

use super::{
    Scaled256,
    arrow::{coefficient, validate},
};
use crate::{
    ConversionError, DecimalOperand,
    bounded::{Value, Wide, div_small, mul_digit},
};

/// Packed decimal field with two digits per byte and the sign in the last
/// four bits. The picture `S9(7)V99` has nine digits and scale two:
///
/// ```
/// use decimal::{Fixed64, PackedDecimal};
/// let field = PackedDecimal::signed(9, 2)?;
/// let mut bytes = [0; 5];
/// field.write(&Fixed64::<2>::from_raw(-12345), &mut bytes)?;
/// assert_eq!(bytes, [0x00, 0x00, 0x12, 0x34, 0x5d]);
/// assert_eq!(field.read(&bytes)?.to_string(), "-123.45");
/// # Ok::<(), decimal::ConversionError>(())
/// ```
///
/// Copy the raw bytes of the record. A transfer that translates EBCDIC to
/// ASCII corrupts packed fields.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct PackedDecimal {
    /// Declared digit count.
    precision: u8,
    /// Decimal places, negative for a picture that ends in `P`.
    scale: i32,
    /// The picture starts with `S`.
    signed: bool,
}

/// Preferred sign codes.
const POSITIVE: u8 = 0xc;
/// Also accepted on input as `0xb`.
const NEGATIVE: u8 = 0xd;
/// Written to every unsigned field.
const UNSIGNED: u8 = 0xf;

impl PackedDecimal {
    /// Field with a sign, such as `S9(7)V99`.
    ///
    /// # Errors
    ///
    /// Rejects a precision outside 1 through 76. COBOL and Db2 allow at
    /// most 31 digits.
    pub fn signed(precision: u8, scale: i32) -> Result<Self, ConversionError> {
        validate(32, precision)?;
        Ok(Self {
            precision,
            scale,
            signed: true,
        })
    }

    /// Field without a sign, such as `9(7)V99`.
    ///
    /// # Errors
    ///
    /// Rejects the same precisions as [`Self::signed`].
    pub fn unsigned(precision: u8, scale: i32) -> Result<Self, ConversionError> {
        Ok(Self {
            signed: false,
            ..Self::signed(precision, scale)?
        })
    }

    /// Bytes occupied by the field.
    #[must_use]
    pub const fn width(self) -> usize {
        self.precision as usize / 2 + 1
    }

    /// Write one exact value with the preferred sign code.
    ///
    /// # Errors
    ///
    /// Rejects a length mismatch, inexact rescaling, overflow, nonfinite
    /// values and a negative value for an unsigned field. The destination
    /// is unchanged on error.
    pub fn write(self, value: &impl DecimalOperand, out: &mut [u8]) -> Result<(), ConversionError> {
        if out.len() != self.width() {
            return Err(ConversionError::Invalid);
        }
        let Value { mut m, neg, .. } = coefficient(value, self.precision, self.scale)?.fields();
        let mut low = match (self.signed, neg) {
            (true, false) => POSITIVE,
            (true, true) => NEGATIVE,
            (false, false) => UNSIGNED,
            (false, true) => return Err(ConversionError::Range),
        };
        for byte in out.iter_mut().rev() {
            let (q, high) = div_small(m, 10);
            *byte = (high as u8) << 4 | low;
            let (q, next) = div_small(q, 10);
            (m, low) = (q, next as u8);
        }
        Ok(())
    }

    /// Read one field. Every sign code of the hardware is accepted, so
    /// `0xa`, `0xc`, `0xe` and `0xf` are positive and `0xb` and `0xd` are
    /// negative.
    ///
    /// # Errors
    ///
    /// Rejects a length mismatch, invalid digit or sign codes, a nonzero
    /// digit beyond the precision and a negative unsigned field. Fields
    /// filled with blanks or low values are therefore errors.
    pub fn read(self, bytes: &[u8]) -> Result<Scaled256, ConversionError> {
        let invalid = Err(ConversionError::Invalid);
        let Some((last, head)) = bytes.split_last() else {
            return invalid;
        };
        if bytes.len() != self.width() {
            return invalid;
        }
        let neg = match last & 0xf {
            0xa | 0xc | 0xe | 0xf => false,
            0xb | 0xd => true,
            _ => return invalid,
        };
        // An even precision leaves the first digit unused.
        let unused = self.precision.is_multiple_of(2) && bytes.first().is_some_and(|b| b >> 4 != 0);
        if unused || neg && !self.signed {
            return invalid;
        }
        let digits = head
            .iter()
            .flat_map(|b| [b >> 4, b & 0xf])
            .chain([last >> 4]);
        let mut m = Wide::ZERO;
        for digit in digits {
            if digit > 9 {
                return invalid;
            }
            m = mul_digit(m, 10) + Wide::from(digit);
        }
        // At most 76 digits fit below the sign bit.
        let [a, b, c, d, ..] = m.into_limbs();
        let n = U256::from_limbs([a, b, c, d]);
        let n = if neg { n.wrapping_neg() } else { n };
        Ok(Scaled256::new(n.into_limbs(), self.scale))
    }
}
