//! Native twelve-byte interchange word.
use crate::ConversionError;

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
