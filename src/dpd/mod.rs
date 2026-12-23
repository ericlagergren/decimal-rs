//! Densely packed decimal interchange.
//!
//! Use [`Dpd`] when the original bits must survive a sign
//! change. Decoding and re-encoding emits canonical declets.

#[cfg(feature = "alloc")]
use alloc::borrow::Cow;
use core::ops;

#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{Decimal32, Decimal64, Decimal128, DecimalOperand};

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

/// Implement raw interchange operations at one word width.
macro_rules! dpd {
    ($t:ty, $decimal:ident) => {
        impl Dpd<$t> {
            /// Preserves all bits, including redundant declets.
            pub const fn from_bits(bits: $t) -> Self {
                Self(bits)
            }

            /// Returns the original interchange word.
            pub const fn to_bits(self) -> $t {
                self.0
            }

            /// Encodes the corresponding BID value as canonical DPD.
            pub const fn from_bid(x: $decimal) -> Self {
                Self(x.to_dpd_bits())
            }

            /// Returns the canonical DPD representation of this value.
            pub const fn canonical(self) -> Self {
                Self::from_bid(self.decode())
            }

            /// Whether the word uses only canonical declets and special-value bits.
            pub const fn is_canonical(self) -> bool {
                self.canonical().0 == self.0
            }

            /// Returns the original DPD word in big-endian order.
            pub const fn to_be_bytes(self) -> [u8; size_of::<$t>()] {
                self.0.to_be_bytes()
            }

            /// Returns the original DPD word in little-endian order.
            pub const fn to_le_bytes(self) -> [u8; size_of::<$t>()] {
                self.0.to_le_bytes()
            }

            /// Reads a big-endian DPD word without canonicalization.
            pub const fn from_be_bytes(bytes: [u8; size_of::<$t>()]) -> Self {
                Self(<$t>::from_be_bytes(bytes))
            }

            /// Reads a little-endian DPD word without canonicalization.
            pub const fn from_le_bytes(bytes: [u8; size_of::<$t>()]) -> Self {
                Self(<$t>::from_le_bytes(bytes))
            }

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
            pub const fn decode(self) -> $decimal {
                $decimal::from_dpd_bits(self.0)
            }
        }

        impl DecimalOperand for Dpd<$t> {
            fn bounded(&self) -> Option<crate::bid::Decoded> {
                Some(self.decode().fields())
            }
            #[cfg(feature = "alloc")]
            fn as_decimal(&self) -> Cow<'_, Decimal> {
                Cow::Owned(self.decode().to_decimal())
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
