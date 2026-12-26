//! Native twelve-byte interchange word.
use core::ops;

use crate::{ConversionError, operators::operators};

/// Raw 96-bit interchange bits for [`crate::Bid96`], [`crate::Dpd96`]
/// and [`crate::Dpd<Bits96>`]. Every twelve-byte sequence is valid.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Hash)]
#[repr(transparent)]
#[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
pub struct Bits96([u8; 12]);

impl Bits96 {
    /// Width of the raw interchange word.
    pub const BITS: u32 = 96;
    /// Read the low 96 bits of an integer.
    pub(crate) const fn low(n: u128) -> Self {
        let [a, b, c, d, e, f, g, h, i, j, k, l, ..] = n.to_le_bytes();
        Self([a, b, c, d, e, f, g, h, i, j, k, l])
    }
    /// Zero-extend to a primitive integer.
    pub const fn to_u128(self) -> u128 {
        let [a, b, c, d, e, f, g, h, i, j, k, l] = self.0;
        u128::from_le_bytes([a, b, c, d, e, f, g, h, i, j, k, l, 0, 0, 0, 0])
    }
    /// Preserve all bits in little-endian byte order.
    pub const fn from_le_bytes(bytes: [u8; 12]) -> Self {
        Self(bytes)
    }
    /// Preserve all bits in big-endian byte order.
    pub const fn from_be_bytes(bytes: [u8; 12]) -> Self {
        let [a, b, c, d, e, f, g, h, i, j, k, l] = bytes;
        Self([l, k, j, i, h, g, f, e, d, c, b, a])
    }
    /// Return little-endian bytes.
    pub const fn to_le_bytes(self) -> [u8; 12] {
        self.0
    }
    /// Return big-endian bytes.
    pub const fn to_be_bytes(self) -> [u8; 12] {
        Self::from_be_bytes(self.0).0
    }
}
impl TryFrom<u128> for Bits96 {
    type Error = ConversionError;
    fn try_from(n: u128) -> Result<Self, Self::Error> {
        if n >> 96 == 0 {
            Ok(Self::low(n))
        } else {
            Err(ConversionError::Range)
        }
    }
}
impl From<Bits96> for u128 {
    fn from(x: Bits96) -> Self {
        x.to_u128()
    }
}

operators! {
    [] Bits96, [];
    & |a, b| Bits96::low(a.to_u128() & b.to_u128());
    | |a, b| Bits96::low(a.to_u128() | b.to_u128());
    ^ |a, b| Bits96::low(a.to_u128() ^ b.to_u128());
}
impl ops::Not for Bits96 {
    type Output = Self;
    fn not(self) -> Self {
        Self::low(!self.to_u128())
    }
}

/// Shift within the word. The distance must be less than its width.
macro_rules! shift {
    ($trait:ident $name:ident $assign:ident $method:ident $op:tt) => {
        impl ops::$trait<u32> for Bits96 {
            type Output = Self;
            #[track_caller]
            fn $name(self, n: u32) -> Self {
                assert!(n < Self::BITS, "shift distance exceeds the word");
                Self::low(self.to_u128() $op n)
            }
        }
        impl ops::$assign<u32> for Bits96 {
            #[track_caller]
            fn $method(&mut self, n: u32) {
                *self = *self $op n;
            }
        }
    };
}
shift!(Shl shl ShlAssign shl_assign <<);
shift!(Shr shr ShrAssign shr_assign >>);
