//! Binary integer decimal (BID) interchange values.
//!
//! Operators round to nearest with ties to even. The
//! `*_round` methods also return the raised [`Status`] flags.
//! Use [`Decimal64::from_bits`] for a raw BID word and
//! [`Decimal64::from_dpd_bits`] for a DPD word.
//!
//! # Examples
//!
//! ```
//! use decimal::{d64, Rounding, Status};
//!
//! let x: d64 = "12.30".parse()?;
//! let bits = x.to_dpd_bits();
//! assert_eq!(d64::from_dpd_bits(bits).to_string(), "12.30");
//!
//! let (quotient, flags) = x.div_round(d64::ZERO, Rounding::HalfEven);
//! assert!(quotient.is_infinite());
//! assert_eq!(flags, Status::DIVISION_BY_ZERO);
//! # Ok::<(), decimal::ParseError>(())
//! ```

use core::{cmp::Ordering, fmt, ops, str::FromStr};

pub(crate) use self::encoding::Decoded;
use self::encoding::Format;
#[cfg(feature = "alloc")]
use crate::{Context, Decimal};
use crate::{ConversionError, Kind, ParseError, Rounding, Status, literal};

mod arithmetic;
mod encoding;

/// Define a BID value and its native operations for one interchange width.
macro_rules! interchange {
    (
        name = $name:ident,
        storage = $storage:ty,
        exponent_bits = $eb:literal,
        digits = $p:literal, emax = $emax:literal, context = $ctx:ident $(,)?
    ) => {
        #[doc = concat!("An IEEE ", stringify!($name), " value stored as BID.")]
        ///
        /// The exponent is biased by the negative of the
        /// minimum stored exponent. [`Self::EMIN`] and
        /// [`Self::EMAX`] refer to the adjusted exponent.
        ///
        /// Parsing rounds to nearest, ties to even. Use
        /// `Self::round_from` (with `alloc`) to select a mode or inspect
        /// rounding flags. Use `TryFrom<&Decimal>` to require
        /// an exact numerical conversion.
        #[repr(transparent)]
        #[derive(Copy, Clone, Debug)]
        #[must_use]
        pub struct $name($storage);

        const _: () = assert!(size_of::<$name>() == size_of::<$storage>());

        impl $name {
            const FORMAT: Format = Format {
                bits: <$storage>::BITS,
                exponent_bits: $eb,
                p: $p,
                emax: $emax,
            };

            /// Number of decimal digits retained.
            pub const DIGITS: usize = $p;

            /// Minimum adjusted exponent of a normal number.
            pub const EMIN: i64 = 1 - $emax;

            /// Maximum adjusted exponent of a finite number.
            pub const EMAX: i64 = $emax;

            /// Largest canonical finite coefficient.
            pub const MAX_COEFFICIENT: $storage = (10 as $storage).pow(Self::DIGITS as u32) - 1;

            const SIGN_MASK: $storage = 1 << (<$storage>::BITS - 1);
            const COMBINATION_SHIFT: u32 = <$storage>::BITS - 6;

            /// Positive zero with quantum one.
            pub const ZERO: Self =
                Self(((-Self::FORMAT.etiny()) as $storage) << (<$storage>::BITS - 1 - $eb));
            /// Positive one.
            pub const ONE: Self = Self(Self::ZERO.0 | 1);

            /// Positive infinity.
            pub const INFINITY: Self = Self(0b11110 << Self::COMBINATION_SHIFT);

            /// Negative infinity.
            pub const NEG_INFINITY: Self = Self(Self::INFINITY.0 | Self::SIGN_MASK);

            /// Quiet NaN.
            pub const NAN: Self = Self(0b11111 << Self::COMBINATION_SHIFT);

            /// Signaling NaN.
            pub const SNAN: Self = Self(63 << (<$storage>::BITS - 7));

            /// Smallest positive subnormal.
            pub const MIN_POSITIVE_SUBNORMAL: Self = Self(1);

            /// Whether the sign bit is set.
            pub const fn is_sign_negative(self) -> bool {
                self.0 & Self::SIGN_MASK != 0
            }

            /// Whether the value is finite.
            pub const fn is_finite(self) -> bool {
                (self.0 >> Self::COMBINATION_SHIFT) & 31 < 30
            }

            /// Whether the value is a NaN.
            pub const fn is_nan(self) -> bool {
                (self.0 >> Self::COMBINATION_SHIFT) & 31 == 31
            }

            /// Whether the value is infinite.
            pub const fn is_infinite(self) -> bool {
                (self.0 >> Self::COMBINATION_SHIFT) & 31 == 30
            }

            /// Signless magnitude with the same trailing bits.
            pub const fn abs(self) -> Self {
                Self(self.0 & !Self::SIGN_MASK)
            }

            /// Compares representations using the decimal total order.
            pub fn total_cmp(&self, b: &Self) -> Ordering {
                self.fields().total_cmp(b.fields())
            }

            /// Fused multiply-add, rounded once to nearest with ties to even.
            pub fn mul_add(self, b: Self, d: Self) -> Self {
                self.mul_add_round(b, d, Rounding::HalfEven).0
            }

            /// Constructs from raw BID bits, preserving noncanonical encodings.
            pub const fn from_bits(bits: $storage) -> Self {
                Self(bits)
            }

            /// Raw BID interchange bits.
            pub const fn to_bits(self) -> $storage {
                self.0
            }

            /// Returns the raw BID word in big-endian order.
            pub const fn to_be_bytes(self) -> [u8; size_of::<$storage>()] {
                self.0.to_be_bytes()
            }

            /// Returns the raw BID word in little-endian order.
            pub const fn to_le_bytes(self) -> [u8; size_of::<$storage>()] {
                self.0.to_le_bytes()
            }

            /// Reads a big-endian BID word without canonicalization.
            pub const fn from_be_bytes(bytes: [u8; size_of::<$storage>()]) -> Self {
                Self(<$storage>::from_be_bytes(bytes))
            }

            /// Reads a little-endian BID word without canonicalization.
            pub const fn from_le_bytes(bytes: [u8; size_of::<$storage>()]) -> Self {
                Self(<$storage>::from_le_bytes(bytes))
            }

            /// Decodes densely packed decimal interchange bits.
            pub const fn from_dpd_bits(bits: $storage) -> Self {
                Self(
                    Self::FORMAT.encode(Self::FORMAT.decode(bits as u128, true), false) as $storage,
                )
            }

            /// Canonical densely packed decimal encoding.
            pub const fn to_dpd_bits(self) -> $storage {
                Self::FORMAT.encode(self.fields(), true) as $storage
            }

            #[cfg(feature = "alloc")]
            /// Lossless conversion to arbitrary precision, canonicalizing redundant encodings.
            pub const fn to_decimal(self) -> Decimal {
                self.fields().decimal()
            }

            /// Decodes a BID word without constructing an allocation-backed value.
            pub(crate) const fn fields(self) -> Decoded {
                Self::FORMAT.decode(self.0 as u128, false)
            }

            /// Re-encodes the value, clearing reserved bits and noncanonical coefficients.
            pub const fn canonical(self) -> Self {
                Self(Self::FORMAT.encode(self.fields(), false) as $storage)
            }

            /// Whether the raw BID encoding is canonical.
            pub const fn is_canonical(self) -> bool {
                self.canonical().0 == self.0
            }

            /// Tests either signed zero, including a noncanonical zero.
            pub const fn is_zero(self) -> bool {
                self.is_finite() && self.fields().coeff == 0
            }

            /// Tests for a signaling NaN without quieting it.
            pub const fn is_signaling(self) -> bool {
                self.is_nan() && self.0 & (1 << (Self::COMBINATION_SHIFT - 1)) != 0
            }

            /// Replaces only the raw sign bit.
            pub const fn with_sign(self, negative: bool) -> Self {
                Self(self.abs().0 | if negative { Self::SIGN_MASK } else { 0 })
            }

            /// Copies the sign without changing the coefficient or diagnostic bits.
            pub const fn copy_sign(self, other: Self) -> Self {
                self.with_sign(other.is_sign_negative())
            }

            #[cfg(feature = "alloc")]
            /// Packs one rounded result and propagates its arithmetic conditions.
            fn pack(x: &Decimal, flags: Status) -> (Self, Status) {
                // A correctly rounded result has at most 34 digits. Fail closed
                // if a future kernel accidentally supplies a wide intermediate.
                match Decoded::from_rounded(x) {
                    Some(fields) => (Self(Self::FORMAT.encode(fields, false) as $storage), flags),
                    None => (Self::NAN, flags | Status::INVALID_OPERATION),
                }
            }

            #[cfg(feature = "alloc")]
            /// Converts a decimal and returns the conditions raised.
            ///
            /// A signaling NaN remains signaling. If the payload is
            /// too long, the least significant digits are retained.
            /// Arithmetic on a signaling NaN subsequently raises
            /// [`Status::INVALID_OPERATION`].
            pub fn round_from(x: &Decimal, mode: Rounding) -> (Self, Status) {
                let mut c = Context::$ctx.with_rounding(mode);
                let mut z = c.round(x);
                if x.is_signaling() {
                    z.kind = Kind::Signaling;
                    c.clear_status();
                }
                Self::pack(&z, c.status())
            }

            /// Adds with explicit rounding and flags.
            pub fn add_round(self, b: Self, r: Rounding) -> (Self, Status) {
                Self::result(Self::FORMAT.add(self.fields(), b.fields(), false, r))
            }

            /// Subtracts with explicit rounding and flags.
            pub fn sub_round(self, b: Self, r: Rounding) -> (Self, Status) {
                Self::result(Self::FORMAT.add(self.fields(), b.fields(), true, r))
            }

            /// Multiplies with explicit rounding and flags.
            pub fn mul_round(self, b: Self, r: Rounding) -> (Self, Status) {
                Self::result(Self::FORMAT.product(self.fields(), b.fields(), None, r))
            }

            /// Divides with explicit rounding and flags.
            pub fn div_round(self, b: Self, r: Rounding) -> (Self, Status) {
                Self::result(Self::FORMAT.divide(self.fields(), b.fields(), r))
            }

            /// Encode fields which have already been rounded once.
            #[inline]
            const fn result((x, flags): (Decoded, Status)) -> (Self, Status) {
                (Self(Self::FORMAT.encode(x, false) as $storage), flags)
            }

            /// Narrow a bounded intermediate directly to the target word.
            pub(crate) fn rounded(v: crate::bounded::Value) -> Self {
                Self::result(Self::FORMAT.round(v, Rounding::HalfEven)).0
            }

            /// Check that a cross-format conversion is numerically exact.
            pub(crate) fn exact(x: Decoded) -> Result<Self, ConversionError> {
                if x.kind != Kind::Finite {
                    if x.coeff >= 10u128.pow($p - 1) {
                        return Err(ConversionError::Inexact);
                    }
                    return Ok(Self::result((x, Status::EMPTY)).0);
                }
                let (v, f) = Self::result(Self::FORMAT.round(x.wide(), Rounding::HalfEven));
                if f.contains(Status::OVERFLOW) {
                    Err(ConversionError::Range)
                } else if f.contains(Status::INEXACT) {
                    Err(ConversionError::Inexact)
                } else {
                    Ok(v)
                }
            }

            /// Fused multiply-add with explicit rounding and flags.
            pub fn mul_add_round(self, b: Self, d: Self, r: Rounding) -> (Self, Status) {
                Self::result(Self::FORMAT.product(self.fields(), b.fields(), Some(d.fields()), r))
            }

            /// Square root rounded to nearest, ties to even.
            pub fn sqrt(self) -> Self {
                Self::result((Self::FORMAT.sqrt(self.fields()), Status::EMPTY)).0
            }
        }

        #[cfg(feature = "alloc")]
        impl TryFrom<&Decimal> for $name {
            type Error = crate::ConversionError;

            fn try_from(x: &Decimal) -> Result<Self, Self::Error> {
                let (z, flags) = Self::round_from(x, Rounding::HalfEven);
                if flags.contains(Status::OVERFLOW) {
                    return Err(crate::ConversionError::Range);
                }
                if flags.contains(Status::INEXACT) || x.is_nan() && x.precision() >= Self::DIGITS {
                    return Err(crate::ConversionError::Inexact);
                }
                Ok(z)
            }
        }

        #[cfg(feature = "alloc")]
        impl From<$name> for Decimal {
            fn from(x: $name) -> Self {
                x.to_decimal()
            }
        }

        impl Default for $name {
            fn default() -> Self {
                Self::ZERO
            }
        }

        impl FromStr for $name {
            type Err = ParseError;

            fn from_str(s: &str) -> Result<Self, ParseError> {
                let (kind, v) = literal::parse(s)?;
                if kind == Kind::Finite {
                    return Ok(Self::rounded(v));
                }
                if v.m >= crate::bounded::ten($p - 1) {
                    return Err(ParseError);
                }
                let x = Decoded {
                    kind,
                    neg: v.neg,
                    exp: 0,
                    coeff: v.m.wrapping_to(),
                };
                Ok(Self::result((x, Status::EMPTY)).0)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                literal::display(self.fields(), f, false)
            }
        }

        impl PartialEq for $name {
            fn eq(&self, b: &Self) -> bool {
                self.fields().compare(b.fields()) == Some(Ordering::Equal)
            }
        }

        impl PartialOrd for $name {
            fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
                self.fields().compare(b.fields())
            }
        }

        impl ops::Add for $name {
            type Output = Self;

            fn add(self, b: Self) -> Self {
                self.add_round(b, Rounding::HalfEven).0
            }
        }

        impl ops::Sub for $name {
            type Output = Self;

            fn sub(self, b: Self) -> Self {
                self.sub_round(b, Rounding::HalfEven).0
            }
        }

        impl ops::Mul for $name {
            type Output = Self;

            fn mul(self, b: Self) -> Self {
                self.mul_round(b, Rounding::HalfEven).0
            }
        }

        impl ops::Div for $name {
            type Output = Self;

            fn div(self, b: Self) -> Self {
                self.div_round(b, Rounding::HalfEven).0
            }
        }

        impl ops::Rem for $name {
            type Output = Self;

            fn rem(self, b: Self) -> Self {
                Self::result((
                    Self::FORMAT.remainder(self.fields(), b.fields()),
                    Status::EMPTY,
                ))
                .0
            }
        }

        impl ops::Neg for &$name {
            type Output = $name;

            fn neg(self) -> $name {
                -*self
            }
        }

        impl ops::Neg for $name {
            type Output = Self;

            fn neg(self) -> Self {
                Self(self.0 ^ Self::SIGN_MASK)
            }
        }
    };
}

interchange! {
    name = Decimal32,
    storage = u32,
    exponent_bits = 8,
    digits = 7, emax = 96, context = DECIMAL32,
}

interchange! {
    name = Decimal64,
    storage = u64,
    exponent_bits = 10,
    digits = 16, emax = 384, context = DECIMAL64,
}

interchange! {
    name = Decimal128,
    storage = u128,
    exponent_bits = 14,
    digits = 34, emax = 6144, context = DECIMAL128,
}
