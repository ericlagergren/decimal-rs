//! Decimal128 division on unpacked interchange fields.

use super::encoding::{Decoded as Word, Format};
use crate::{Rounding, Status};

impl Format {
    /// Divide decimal128 numbers with the preferred exponent of an exact
    /// quotient. The other widths use the limb kernel.
    #[inline(always)]
    pub(super) const fn divide(self, a: Word, b: Word, r: Rounding) -> (Word, Status) {
        self.division_dispatch(
            a,
            b,
            r,
            cfg!(target_arch = "aarch64"),
            &crate::bounded::compact::POW10,
        )
    }
}
