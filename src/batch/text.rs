//! Pack decimal fields into caller-owned bytes with cumulative offsets.
use core::fmt::{self, Display, Write};

use crate::DecimalClassify;

/// Failure to pack a batch of decimal strings.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FormatError {
    /// The offsets slice needs one more entry than the input.
    Length,
    /// Only complete rows have been committed.
    Capacity {
        /// Zero-based index of the first field that did not fit.
        index: usize,
        /// Number of bytes occupied by all preceding fields.
        written: usize,
    },
}

impl Display for FormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Length => f.write_str("expected one more offset than decimal fields"),
            Self::Capacity { index, written } => {
                write!(
                    f,
                    "decimal row {index} exceeds buffer after {written} bytes"
                )
            }
        }
    }
}

impl core::error::Error for FormatError {}

/// Stage short rows. For a longer row, continue counting up to the available
/// capacity so even an extreme scale cannot force an unbounded preflight.
struct Field<'a> {
    /// Staging area or an exact-size output slice on a second pass.
    buf: &'a mut [u8],
    /// Bytes observed so far.
    used: usize,
    /// Remaining capacity at the beginning of this row.
    limit: usize,
}

impl Write for Field<'_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.used.checked_add(s.len()).ok_or(fmt::Error)?;
        if end > self.limit {
            return Err(fmt::Error);
        }
        if let Some(slot) = self.buf.get_mut(self.used..end) {
            slot.copy_from_slice(s.as_bytes());
        }
        self.used = end;
        Ok(())
    }
}

/// Pack the default `Display` text of each bounded decimal without separators.
///
/// Provide `values.len() + 1` offsets. The first is set to zero and subsequent
/// entries give the end of each field in bytes. Returns the total bytes used.
/// No heap storage is needed. Long fields are rendered twice to verify that
/// the whole row fits before committing it.
///
/// ```
/// use decimal::{Fixed64, batch};
/// let values = [Fixed64::<2>::from_raw(-50), Fixed64::from_raw(123)];
/// let mut buf = [0; 32];
/// let mut offsets = [0; 3];
/// let n = batch::format(&values, &mut buf, &mut offsets)?;
/// assert_eq!(&buf[..n], b"-0.501.23");
/// assert_eq!(offsets, [0, 5, 9]);
/// # Ok::<(), batch::FormatError>(())
/// ```
///
/// # Errors
///
/// A length mismatch leaves both slices unchanged. On insufficient space,
/// bytes and offsets up through the last complete field are valid. Remaining
/// bytes and offsets are untouched.
pub fn format<T: DecimalClassify + Copy + Display>(
    values: &[T],
    bytes: &mut [u8],
    offsets: &mut [usize],
) -> Result<usize, FormatError> {
    let Some((first, ends)) = offsets.split_first_mut() else {
        return Err(FormatError::Length);
    };
    if ends.len() != values.len() {
        return Err(FormatError::Length);
    }
    *first = 0;
    let mut written = 0;
    let mut scratch = [0; 128];
    for (index, (value, end)) in values.iter().zip(ends).enumerate() {
        let err = FormatError::Capacity { index, written };
        let mut row = Field {
            buf: &mut scratch,
            used: 0,
            limit: bytes.len() - written,
        };
        write!(row, "{value}").map_err(|_| err)?;
        let n = row.used;
        // The preflight limited n to bytes.len() - written.
        let next = written + n;
        let dst = bytes.get_mut(written..next).ok_or(err)?;
        if let Some(text) = scratch.get(..n) {
            dst.copy_from_slice(text);
        } else {
            let mut direct = Field {
                buf: dst,
                used: 0,
                limit: n,
            };
            write!(direct, "{value}").map_err(|_| err)?;
        }
        *end = next;
        written = next;
    }
    Ok(written)
}
