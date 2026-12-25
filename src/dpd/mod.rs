//! Densely packed decimal interchange.
//!
//! [`Dpd32`], [`Dpd64`], [`Dpd96`] and [`Dpd128`] use numerical comparisons and
//! arithmetic. [`Dpd`] compares the original bits, including redundant
//! declets. Sign changes preserve those bits on both forms.
//!
//! ```
//! use decimal::{Bid64, Dpd64, Rounding, Status};
//!
//! let x = "1.25".parse::<Dpd64>()?;
//! assert_eq!((x + x).to_string(), "2.50");
//! assert_eq!(Bid64::from(x).to_dpd_bits(), x.to_bits());
//! let (z, flags) = x.div_round(Dpd64::ZERO, Rounding::HalfEven);
//! assert!(z.is_infinite());
//! assert_eq!(flags, Status::DIVISION_BY_ZERO);
//! # Ok::<(), decimal::ParseError>(())
//! ```

#[cfg(feature = "alloc")]
use alloc::borrow::Cow;
use core::ops;

#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{Bid32, Bid64, Bid96, Bid128, Bid256, DecimalOperand};

mod encoding;

pub(crate) use encoding::{DECODE, ENCODE};

#[doc(inline)]
pub use crate::interchange::{Dpd32, Dpd64, Dpd96, Dpd128, Dpd256};

/// Raw densely packed decimal interchange bits.
///
/// Changing the sign preserves all the other bits, including
/// redundant declets and reserved NaN payload bits. Use a
/// `u32`, `u64`, [`crate::Bits96`], `u128` or [`crate::Bits256`] word for the corresponding width.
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
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct Dpd<T>(pub T);

/// Implement raw interchange operations at one word width.
macro_rules! dpd {
    ($t:ty, $decimal:ident, $numeric:ident) => {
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
                Self(self.numeric().to_dpd_bits())
            }

            /// Whether the word uses only canonical declets and special-value bits.
            pub const fn is_canonical(self) -> bool {
                self.numeric().is_canonical()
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
                Self(self.numeric().with_sign(negative).to_bits())
            }

            /// Reads the raw sign bit.
            pub const fn is_sign_negative(self) -> bool {
                self.numeric().is_sign_negative()
            }

            /// Interpret these bits as a numeric DPD value without transcoding.
            pub const fn numeric(self) -> $numeric {
                $numeric::from_bits(self.0)
            }

            /// Transcode to the corresponding BID value.
            pub const fn decode(self) -> $decimal {
                $decimal::from_dpd_bits(self.0)
            }
        }

        impl From<Dpd<$t>> for $decimal {
            /// Transcode to canonical BID, preserving the sign and quantum.
            fn from(raw: Dpd<$t>) -> Self {
                raw.decode()
            }
        }

        impl From<$decimal> for Dpd<$t> {
            /// Transcode to canonical DPD, preserving the sign and quantum.
            fn from(x: $decimal) -> Self {
                Self::from_bid(x)
            }
        }

        impl From<Dpd<$t>> for $numeric {
            fn from(raw: Dpd<$t>) -> Self {
                raw.numeric()
            }
        }

        impl From<$numeric> for Dpd<$t> {
            fn from(x: $numeric) -> Self {
                Self(x.to_bits())
            }
        }

        impl crate::traits::number::SealedOperand for Dpd<$t> {}

        impl DecimalOperand for Dpd<$t> {
            fn bounded(&self) -> Option<crate::interchange::Decoded> {
                self.numeric().bounded()
            }
            fn wide_word(&self) -> Option<crate::interchange::Fields> {
                self.numeric().wide_word()
            }

            #[cfg(feature = "alloc")]
            fn as_decimal(&self) -> Cow<'_, Decimal> {
                Cow::Owned(self.numeric().to_decimal())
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

dpd!(u32, Bid32, Dpd32);
dpd!(u64, Bid64, Dpd64);
dpd!(crate::Bits96, Bid96, Dpd96);
dpd!(u128, Bid128, Dpd128);
dpd!(crate::Bits256, Bid256, Dpd256);
