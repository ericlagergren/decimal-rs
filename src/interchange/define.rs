//! Declarations of the ten interchange types.

/// Define the numeric API once for both coefficient encodings.
macro_rules! interchange {
    (name=$name:ident, encoding=$encoding:literal, dpd=$dpd:literal,storage=Bits256,exponent_bits=$eb:literal,digits=$p:literal,emax=$emax:literal,context=$ctx:ident,) => {
        #[doc=concat!("Decimal256 in ",$encoding," encoding, with 70 significant digits.")]
        #[repr(transparent)]
        #[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
        #[derive(Debug, Clone, Copy)]
        #[must_use]
        #[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
        pub struct $name(Bits256);
        impl Sealed for $name {
            const DPD: bool = $dpd;

            fn unpack(self) -> Fields {
                self.fields()
            }

            fn pack(x: Fields) -> Self {
                Self::encode(x)
            }
        }
        impl $name {
            const FORMAT: wide::Format256 = wide::Format256;
            const MATH: Format = wide::SPEC;
            /// Significant digits.
            pub const DIGITS: usize = $p;
            /// Least normal adjusted exponent.
            pub const EMIN: i64 = 1 - $emax;
            /// Largest adjusted exponent.
            pub const EMAX: i64 = $emax;
            /// Largest finite coefficient.
            pub const MAX_COEFFICIENT: Bits256 = Fields::MAX;
            /// Positive zero at exponent zero.
            pub const ZERO: Self = Self::encode(Fields::finite(false, 0, 0));
            /// Positive one.
            pub const ONE: Self = Self::encode(Fields::finite(false, 1, 0));
            /// Positive infinity.
            pub const INFINITY: Self = Self::encode(Fields::special(false, Kind::Infinite));
            /// Negative infinity.
            pub const NEG_INFINITY: Self = Self::INFINITY.with_sign(true);
            /// Quiet NaN.
            pub const NAN: Self = Self::encode(Fields::special(false, Kind::Quiet));
            /// Signaling NaN.
            pub const SNAN: Self = Self::encode(Fields::special(false, Kind::Signaling));
            /// Largest finite number.
            pub const MAX: Self = Self::encode(Fields::new(false, Fields::MAX, Self::MATH.etop()));
            /// Smallest finite number.
            pub const MIN: Self = Self::MAX.with_sign(true);
            /// Least positive normal number.
            pub const MIN_POSITIVE: Self = Self::encode(Fields::new(
                false,
                wide::maximum(0).wrapping_add(Bits256::ONE),
                Self::MATH.etiny(),
            ));
            /// Distance to the successor of one.
            pub const EPSILON: Self = Self::encode(Fields::finite(false, 1, -69));
            /// Least positive subnormal number.
            pub const MIN_POSITIVE_SUBNORMAL: Self = Self(Bits256::ONE);
            /// Test the raw sign bit.
            pub const fn is_sign_negative(self) -> bool {
                wide::high(self.0) >> 63 != 0
            }
            /// Test for a finite number.
            pub const fn is_finite(self) -> bool {
                (wide::high(self.0) >> 58) & 31 < 30
            }
            /// Test for infinity.
            pub const fn is_infinite(self) -> bool {
                (wide::high(self.0) >> 58) & 31 == 30
            }
            /// Test for either kind of NaN.
            pub const fn is_nan(self) -> bool {
                (wide::high(self.0) >> 58) & 31 == 31
            }
            /// Test for a signaling NaN.
            pub const fn is_signaling(self) -> bool {
                (wide::high(self.0) >> 57) & 63 == 63
            }
            /// Test for either signed zero.
            pub const fn is_zero(self) -> bool {
                self.is_finite() && self.fields().coeff.const_is_zero()
            }
            /// Replace only the sign bit.
            pub const fn with_sign(self, neg: bool) -> Self {
                Self(wide::header(
                    self.0,
                    (wide::high(self.0) & (u64::MAX >> 1)) | ((neg as u64) << 63),
                ))
            }
            /// Copy the sign bit.
            pub const fn copy_sign(self, other: Self) -> Self {
                self.with_sign(other.is_sign_negative())
            }
            /// Remove the sign bit.
            pub const fn abs(self) -> Self {
                self.with_sign(false)
            }
            /// Decode a BID word and canonicalize it.
            pub const fn from_bid_bits(bits: Bits256) -> Self {
                Self::encode(Fields::decode(bits, false))
            }
            /// Decode a DPD word and canonicalize it.
            pub const fn from_dpd_bits(bits: Bits256) -> Self {
                Self::encode(Fields::decode(bits, true))
            }
            /// Canonical BID representation.
            pub const fn to_bid_bits(self) -> Bits256 {
                self.fields().encode(false)
            }
            /// Canonical DPD representation.
            pub const fn to_dpd_bits(self) -> Bits256 {
                self.fields().encode(true)
            }
            /// Remove redundant encodings.
            pub const fn canonical(self) -> Self {
                Self::encode(self.fields())
            }
            /// Test for a canonical encoding.
            pub const fn is_canonical(self) -> bool {
                self.0.const_eq(&self.canonical().0)
            }
            /// Pack a rounded result.
            const fn encode(x: Fields) -> Self {
                Self(x.encode($dpd))
            }
            /// Sign, magnitude and exponent of a finite number.
            pub(crate) const fn limb_term(self) -> Term<4> {
                let x = self.fields();
                (x.neg, x.coeff.into_limbs(), x.exp)
            }
            /// Store an exact number at a supported exponent, unless it has
            /// too many digits.
            pub(crate) const fn from_limb_term((neg, m, e): Term<4>) -> Option<Self> {
                const LIMIT: [u64; 4] = Fields::MAX.into_limbs();
                if crate::limbs::sub(LIMIT, m, false).1 {
                    return None;
                }
                Some(Self::encode(Fields::new(neg, Bits256::from_limbs(m), e)))
            }
            /// Unpack the native word.
            pub(crate) const fn fields(self) -> Fields {
                Fields::decode(self.0, $dpd)
            }
            /// Decode a same-width operand directly.
            fn operand<B: DecimalEncoding<Bits = Bits256>>(b: B) -> Fields {
                Self::unpack_word(b.to_bits(), B::DPD)
            }
            /// Decode native bits of either encoding.
            const fn unpack_word(bits: Bits256, dpd: bool) -> Fields {
                Fields::decode(bits, dpd)
            }
            /// Pack a certified elementary result.
            const fn math_result(z: (Fields, Status)) -> (Self, Status) {
                Self::result(z)
            }
            #[cfg(feature = "alloc")]
            /// Convert to an arbitrary-precision decimal without loss.
            pub fn to_decimal(self) -> Decimal {
                self.fields().decimal()
            }
        }
        numeric!($name, Bits256, Fields, $p, $ctx);
    };

    (
        name = $name:ident, encoding = $encoding:literal, dpd = $dpd:literal,
        storage = $storage:ident,
        exponent_bits = $eb:literal,
        digits = $p:literal, emax = $emax:literal, context = $ctx:ident $(,)?
    ) => {
        #[doc = concat!("An IEEE ", stringify!($name), " value stored as ", $encoding, ".")]
        ///
        /// The exponent is biased by the negative of the
        /// minimum stored exponent. [`Self::EMIN`] and
        /// [`Self::EMAX`] refer to the adjusted exponent.
        ///
        /// Ordinary parsing rounds to nearest, ties to even. Use
        /// [`Self::parse_round`] for explicit rounding and flags or
        /// [`Self::parse_exact`] to reject loss of value.
        /// For decimal operands, use [`Self::try_from_with_status`] or
        /// [`crate::DecimalConvert::try_from_exact`].
        #[repr(transparent)]
        #[cfg_attr(feature = "bytemuck", derive(bytemuck::Pod, bytemuck::Zeroable))]
        #[derive(Copy, Clone, Debug)]
        #[must_use]
        #[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
        pub struct $name($storage);

        const _: () = assert!(size_of::<$name>() == size_of::<$storage>());

        impl Sealed for $name {
            const DPD: bool = $dpd;

            fn unpack(self) -> Fields {
                self.fields().into()
            }

            fn pack(x: Fields) -> Self {
                // At most 34 digits, so the narrow carrier always fits.
                x.compact().map_or(Self::NAN, Self::encode)
            }
        }

        impl $name {
            const MATH: Format = Self::FORMAT;
            /// Decode either encoding directly.
            fn operand<B: DecimalEncoding<Bits = $storage>>(b: B) -> Decoded {
                Self::unpack_word(b.to_bits(), B::DPD)
            }
            /// Decode native bits of either encoding.
            const fn unpack_word(bits: $storage, dpd: bool) -> Decoded {
                Self::FORMAT.decode(widen!($storage, bits), dpd)
            }
            /// The endpoint decision has already checked the destination width.
            const fn math_result((x, f): (Fields, Status)) -> (Self, Status) {
                match x.compact() {
                    Some(v) => Self::result((v, f)),
                    None => (Self::NAN, Status::INSUFFICIENT_STORAGE),
                }
            }
            /// Extend without changing any of the stored bits.
            const fn word(self) -> u128 {
                widen!($storage, self.0)
            }
            /// The supplied encoding already fits this type.
            const fn from_word(word: u128) -> Self {
                Self(narrow!($storage, word))
            }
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
            pub const MAX_COEFFICIENT: $storage =
                narrow!($storage, 10u128.pow(Self::DIGITS as u32) - 1);

            const SIGN_MASK: u128 = 1 << (<$storage>::BITS - 1);
            const COMBINATION_SHIFT: u32 = <$storage>::BITS - 6;

            /// Positive zero with quantum one.
            pub const ZERO: Self = Self::encode(Decoded::finite(false, 0, 0));

            /// Positive one.
            pub const ONE: Self = Self::encode(Decoded::finite(false, 1, 0));

            /// Positive infinity.
            pub const INFINITY: Self = Self::from_word(0b11110 << Self::COMBINATION_SHIFT);

            /// Negative infinity.
            pub const NEG_INFINITY: Self = Self::from_word(Self::INFINITY.word() | Self::SIGN_MASK);

            /// Quiet NaN.
            pub const NAN: Self = Self::from_word(0b11111 << Self::COMBINATION_SHIFT);

            /// Signaling NaN.
            pub const SNAN: Self = Self::from_word(63 << (<$storage>::BITS - 7));

            /// Largest positive finite number.
            pub const MAX: Self = Self::encode(Decoded::finite(
                false,
                10u128.pow(Self::DIGITS as u32) - 1,
                Self::FORMAT.etop(),
            ));

            /// Most negative finite number.
            pub const MIN: Self = Self::MAX.with_sign(true);

            /// Smallest positive normal number.
            pub const MIN_POSITIVE: Self = Self::encode(Decoded::finite(
                false,
                10u128.pow($p - 1),
                Self::FORMAT.etiny(),
            ));

            /// Distance from one to the next larger number.
            pub const EPSILON: Self = Self::encode(Decoded::finite(false, 1, 1 - $p));

            /// Smallest positive subnormal.
            pub const MIN_POSITIVE_SUBNORMAL: Self = Self::from_word(1);

            /// Whether the sign bit is set.
            pub const fn is_sign_negative(self) -> bool {
                self.word() & Self::SIGN_MASK != 0
            }

            /// Whether the value is finite.
            pub const fn is_finite(self) -> bool {
                (self.word() >> Self::COMBINATION_SHIFT) & 31 < 30
            }

            /// Whether the value is a NaN.
            pub const fn is_nan(self) -> bool {
                (self.word() >> Self::COMBINATION_SHIFT) & 31 == 31
            }

            /// Whether the value is infinite.
            pub const fn is_infinite(self) -> bool {
                (self.word() >> Self::COMBINATION_SHIFT) & 31 == 30
            }

            /// Signless magnitude with the same trailing bits.
            pub const fn abs(self) -> Self {
                Self::from_word(self.word() & !Self::SIGN_MASK)
            }

            /// Read BID bits and canonicalize redundant encodings.
            pub const fn from_bid_bits(bits: $storage) -> Self {
                Self::encode(Self::FORMAT.decode(widen!($storage, bits), false))
            }

            /// Canonical binary integer decimal encoding.
            pub const fn to_bid_bits(self) -> $storage {
                narrow!($storage, Self::FORMAT.encode(self.fields(), false))
            }

            /// Read DPD bits and canonicalize redundant encodings.
            pub const fn from_dpd_bits(bits: $storage) -> Self {
                if $dpd {
                    Self::from_bits(bits).canonical()
                } else {
                    Self::encode(Self::FORMAT.decode(widen!($storage, bits), true))
                }
            }

            /// Canonical densely packed decimal encoding.
            pub const fn to_dpd_bits(self) -> $storage {
                if $dpd {
                    self.canonical().0
                } else {
                    narrow!($storage, Self::FORMAT.encode(self.fields(), true))
                }
            }

            /// Pack fields that already fit this format.
            #[inline]
            pub(crate) const fn encode(x: Decoded) -> Self {
                Self::from_word(Self::FORMAT.encode(x, $dpd))
            }
            /// Sign, magnitude and exponent of a finite number.
            pub(crate) const fn limb_term(self) -> Term<2> {
                let x = self.fields();
                (x.neg, crate::limbs::unpair(x.coeff), x.exp)
            }
            /// Store an exact number at a supported exponent, unless it has
            /// too many digits.
            pub(crate) const fn from_limb_term((neg, m, e): Term<2>) -> Option<Self> {
                let m = crate::limbs::pair(m);
                if m >= 10u128.pow($p) {
                    return None;
                }
                Some(Self::encode(Decoded::finite(neg, m, e)))
            }

            #[cfg(feature = "alloc")]
            /// Lossless conversion to arbitrary precision, canonicalizing redundant encodings.
            pub const fn to_decimal(self) -> Decimal {
                self.fields().decimal()
            }

            /// Unpack the native coefficient directly into the shared arithmetic format.
            pub(crate) const fn fields(self) -> Decoded {
                Self::FORMAT.decode(self.word(), $dpd)
            }

            /// Returns the canonical encoding, preserving the value and quantum.
            pub const fn canonical(self) -> Self {
                if $dpd {
                    // The continuation holds 2, 5, 8 or 11 ten-bit declets.
                    const TAIL: u128 = (1 << (10 * (($p - 1) / 3))) - 1;
                    const LANES: u128 = (TAIL / 1023) << 1;
                    // Count bits from the right. A declet with bits 1, 2, 3,
                    // 5 and 6 set encodes three large digits (8 or 9).
                    // Mark bit 1 in each such lane and clear its ignored
                    // bits 8 and 9. No other declet has redundant bits.
                    let x = self.word();
                    let pairs = x & (x >> 1);
                    let hits = LANES & pairs & (pairs >> 1) & (pairs >> 4);
                    let repaired = x & !((hits << 7) | (hits << 8));
                    if self.is_finite() {
                        Self::from_word(repaired)
                    } else if self.is_infinite() {
                        Self::from_word(x & (Self::SIGN_MASK | Self::INFINITY.word()))
                    } else {
                        // Keep the NaN selector and the canonical payload.
                        Self::from_word(repaired & (Self::SIGN_MASK | Self::SNAN.word() | TAIL))
                    }
                } else {
                    Self::encode(self.fields())
                }
            }

            /// Whether the raw native encoding is canonical.
            pub const fn is_canonical(self) -> bool {
                self.canonical().word() == self.word()
            }

            /// Tests either signed zero, including a noncanonical zero.
            pub const fn is_zero(self) -> bool {
                self.is_finite() && self.fields().coeff == 0
            }

            /// Tests for a signaling NaN without quieting it.
            pub const fn is_signaling(self) -> bool {
                self.is_nan() && self.word() & (1 << (Self::COMBINATION_SHIFT - 1)) != 0
            }

            /// Replaces only the raw sign bit.
            pub const fn with_sign(self, negative: bool) -> Self {
                Self::from_word(self.abs().word() | if negative { Self::SIGN_MASK } else { 0 })
            }

            /// Copies the sign without changing the coefficient or diagnostic bits.
            pub const fn copy_sign(self, other: Self) -> Self {
                self.with_sign(other.is_sign_negative())
            }
        }
        numeric!($name, $storage, Decoded, $p, $ctx);
    };
}

/// Declare a matching pair with identical precision and exponent bounds.
/// Converting between them canonicalizes redundant bits and preserves the
/// sign, quantum, NaN kind and diagnostic payload.
macro_rules! pair {
    ($bid:ident, $dpd:ident, $word:ident, $eb:literal, $p:literal, $emax:literal, $ctx:ident) => {
        interchange! {
            name = $bid, encoding = "BID", dpd = false,
            storage = $word, exponent_bits = $eb,
            digits = $p, emax = $emax, context = $ctx,
        }

        interchange! {
            name = $dpd, encoding = "DPD", dpd = true,
            storage = $word, exponent_bits = $eb,
            digits = $p, emax = $emax, context = $ctx,
        }

        impl From<$bid> for $dpd {
            fn from(x: $bid) -> Self {
                Self::encode(x.fields())
            }
        }

        impl From<$dpd> for $bid {
            fn from(x: $dpd) -> Self {
                Self::encode(x.fields())
            }
        }
    };
}
