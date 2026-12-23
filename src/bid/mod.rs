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

use self::encoding::Format;
use crate::{Context, Decimal, Kind, ParseError, Rounding, Status};

mod encoding;

macro_rules! interchange {
    (
        name = $name:ident,
        storage = $storage:ty,
        exponent_bits = $eb:literal,
        context = $ctx:ident $(,)?
    ) => {
        #[doc = concat!("An IEEE ", stringify!($name), " value stored as BID.")]
        ///
        /// The exponent is biased by the negative of the
        /// minimum stored exponent. [`Self::EMIN`] and
        /// [`Self::EMAX`] refer to the adjusted exponent.
        ///
        /// Parsing rounds to nearest, ties to even. Use
        /// [`Self::round_from`] to select a mode or inspect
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
                ctx: Context::$ctx,
            };

            /// Number of decimal digits retained.
            pub const DIGITS: usize = Context::$ctx.precision();

            /// Minimum adjusted exponent of a normal number.
            pub const EMIN: i64 = Context::$ctx.exponents().0;

            /// Maximum adjusted exponent of a finite number.
            pub const EMAX: i64 = Context::$ctx.exponents().1;

            /// Largest canonical finite coefficient.
            pub const MAX_COEFFICIENT: $storage = (10 as $storage).pow(Self::DIGITS as u32) - 1;

            const SIGN_MASK: $storage = 1 << (<$storage>::BITS - 1);
            const COMBINATION_SHIFT: u32 = <$storage>::BITS - 6;

            /// Positive zero with quantum one.
            pub const ZERO: Self =
                Self(((-Context::$ctx.etiny()) as $storage) << (<$storage>::BITS - 1 - $eb));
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
                self.to_decimal().total_cmp(&b.to_decimal())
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

            /// Decodes densely packed decimal interchange bits.
            pub fn from_dpd_bits(bits: $storage) -> Self {
                Self::pack(&Self::FORMAT.decode(bits as u128, true))
            }

            /// Canonical densely packed decimal encoding.
            pub fn to_dpd_bits(self) -> $storage {
                Self::FORMAT.encode(&self.to_decimal(), true) as $storage
            }

            /// Lossless conversion to arbitrary precision, canonicalizing redundant encodings.
            pub fn to_decimal(self) -> Decimal {
                Self::FORMAT.decode(self.0 as u128, false)
            }

            fn pack(x: &Decimal) -> Self {
                Self(Self::FORMAT.encode(x, false) as $storage)
            }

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
                (Self::pack(&z), c.status())
            }

            /// Adds with explicit rounding and flags.
            pub fn add_round(self, b: Self, r: Rounding) -> (Self, Status) {
                self.eval(b, r, Context::add)
            }

            /// Subtracts with explicit rounding and flags.
            pub fn sub_round(self, b: Self, r: Rounding) -> (Self, Status) {
                self.eval(b, r, Context::sub)
            }

            /// Multiplies with explicit rounding and flags.
            pub fn mul_round(self, b: Self, r: Rounding) -> (Self, Status) {
                self.eval(b, r, Context::mul)
            }

            /// Divides with explicit rounding and flags.
            pub fn div_round(self, b: Self, r: Rounding) -> (Self, Status) {
                self.eval(b, r, Context::div)
            }

            fn eval(
                self,
                b: Self,
                r: Rounding,
                op: fn(&mut Context, &Decimal, &Decimal) -> Decimal,
            ) -> (Self, Status) {
                let mut c = Context::$ctx.with_rounding(r);
                let z = op(&mut c, &self.to_decimal(), &b.to_decimal());
                (Self::pack(&z), c.status())
            }

            /// Fused multiply-add with explicit rounding and flags.
            pub fn mul_add_round(self, b: Self, d: Self, r: Rounding) -> (Self, Status) {
                let mut c = Context::$ctx.with_rounding(r);
                let z = c.fma(&self.to_decimal(), &b.to_decimal(), &d.to_decimal());
                (Self::pack(&z), c.status())
            }

            /// Square root rounded to nearest, ties to even.
            pub fn sqrt(self) -> Self {
                let mut c = Context::$ctx;
                Self::pack(&c.sqrt(&self.to_decimal()))
            }
        }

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
                let x = s.parse::<Decimal>()?;
                if x.is_nan() && x.precision() >= Self::FORMAT.ctx.p {
                    return Err(ParseError);
                }
                Ok(Self::round_from(&x, Rounding::HalfEven).0)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.to_decimal().fmt(f)
            }
        }

        impl PartialEq for $name {
            fn eq(&self, b: &Self) -> bool {
                self.to_decimal() == b.to_decimal()
            }
        }

        impl PartialOrd for $name {
            fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
                self.to_decimal().partial_cmp(&b.to_decimal())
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
                self.eval(b, Rounding::HalfEven, Context::rem).0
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
    context = DECIMAL32,
}

interchange! {
    name = Decimal64,
    storage = u64,
    exponent_bits = 10,
    context = DECIMAL64,
}

interchange! {
    name = Decimal128,
    storage = u128,
    exponent_bits = 14,
    context = DECIMAL128,
}
