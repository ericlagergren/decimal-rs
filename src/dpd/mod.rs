//! Densely packed decimal interchange.
//!
//! Use [`Dpd`] when the original bits must survive a sign
//! change. Decoding and re-encoding emits canonical declets.

use core::ops;

use crate::{Decimal32, Decimal64, Decimal128};

mod encoding;

pub(crate) use encoding::{DECODE, ENCODE};

/// Raw densely packed decimal interchange bits.
///
/// Changing the sign preserves all the other bits, including
/// redundant declets and reserved NaN payload bits. Use a
/// `u32`, `u64`, or `u128` word for the corresponding width.
///
/// ```
/// use decimal::{Dpd, d64};
///
/// let raw = Dpd(d64::ONE.to_dpd_bits());
/// assert_eq!((-raw).decode(), -d64::ONE);
/// assert_eq!((-(-raw)).0, raw.0);
/// ```
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[repr(transparent)]
pub struct Dpd<T>(pub T);

macro_rules! dpd {
    ($t:ty, $decimal:ident) => {
        impl Dpd<$t> {
            /// Changes only the sign bit.
            pub const fn with_sign(self, negative: bool) -> Self {
                let mask = 1 << (<$t>::BITS - 1);
                Self((self.0 & !mask) | if negative { mask } else { 0 })
            }

            /// Reads the raw sign bit.
            pub const fn is_sign_negative(self) -> bool {
                self.0 >> (<$t>::BITS - 1) != 0
            }

            /// Decodes to the corresponding IEEE value.
            pub fn decode(self) -> $decimal {
                $decimal::from_dpd_bits(self.0)
            }
        }

        impl ops::Neg for Dpd<$t> {
            type Output = Self;

            fn neg(self) -> Self {
                self.with_sign(!self.is_sign_negative())
            }
        }
    };
}

dpd!(u32, Decimal32);
dpd!(u64, Decimal64);
dpd!(u128, Decimal128);
