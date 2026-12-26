//! Decimal floating point with densely packed decimal digits (DPD).
//!
//! A declet packs three decimal digits into ten bits. Some bit patterns
//! represent the same digits. Choose the kind of equality you need.
//!
//! - [`Dpd`] wraps a word and compares every bit. Use it to forward a record
//!   unchanged, including redundant declets.
//! - [`Dpd32`], [`Dpd64`] and [`Dpd128`] are IEEE 754 numerical values.
//!   [`Dpd96`] and [`Dpd256`] extend the format. These types compare by
//!   value and support the same operations as [BID](crate::bid).
//!
//! ```
//! use numkit::{Bid64, Dpd, Dpd64, dec};
//!
//! let word = Dpd(dec!(7.50 as Bid64).to_dpd_bits());
//! let price: Dpd64 = word.numeric();
//! assert_eq!(price.to_bits(), word.0);
//! assert_eq!(price, dec!(7.5 as Dpd64));
//!
//! let twice: Dpd64 = price * dec!(2 as Bid64);
//! assert_eq!(twice, dec!(15 as Dpd64));
//! assert_eq!(word.decode(), dec!(7.50 as Bid64));
//! ```
//!
//! `numeric()` keeps the original DPD bits. `decode()` converts to canonical
//! BID. In mixed arithmetic at one width, the left operand selects the
//! result encoding. The `large-dpd-tables` feature spends 8 KiB of additional
//! read-only storage to accelerate decoding at 64, 96 and 128 bits.

#[cfg(feature = "alloc")]
use alloc::borrow::Cow;

#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, DecimalOperand,
    operators::{accumulate, negate, operators},
};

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
/// use numkit::{Dpd, d64};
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

        // Results are canonical. Negation changes only the sign bit.
        operators! {
            [] Dpd<$t>, [];
            + |a, b| (a.numeric() + b.numeric()).into();
            - |a, b| (a.numeric() - b.numeric()).into();
            * |a, b| (a.numeric() * b.numeric()).into();
            / |a, b| (a.numeric() / b.numeric()).into();
            % |a, b| (a.numeric() % b.numeric()).into();
        }
        negate!([] Dpd<$t>, []; |a| a.with_sign(!a.is_sign_negative()));
        accumulate!([] Dpd<$t>, []; $numeric::ZERO.into(), $numeric::ONE.into());
    };
}

dpd!(u32, Bid32, Dpd32);
dpd!(u64, Bid64, Dpd64);
dpd!(crate::Bits96, Bid96, Dpd96);
dpd!(u128, Bid128, Dpd128);
dpd!(crate::Bits256, Bid256, Dpd256);
