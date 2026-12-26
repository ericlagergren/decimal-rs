//! Declarations of the ten interchange types.

/// Define the numeric API once for both coefficient encodings.
macro_rules! interchange {
    (name=$name:ident, encoding=$encoding:literal, dpd=$dpd:literal,storage=Bits256,digits=$p:literal,emax=$emax:literal,context=$ctx:ident,) => {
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
            /// Smallest quantum exponent.
            const ETINY: i64 = <layout!(Bits256) as kernel::Layout<_>>::LOW;
            /// Largest quantum exponent.
            const ETOP: i64 = <layout!(Bits256) as kernel::Layout<_>>::HIGH;
            const MATH: Math<layout!(Bits256), { layout!(count Bits256) }> = Math::NEW;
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
            pub const MAX: Self = Self::encode(Fields::new(false, Fields::MAX, Self::ETOP));
            /// Smallest finite number.
            pub const MIN: Self = Self::MAX.with_sign(true);
            /// Least positive normal number.
            pub const MIN_POSITIVE: Self = Self::encode(Fields::new(
                false,
                wide::maximum(0).wrapping_add(Bits256::ONE),
                Self::ETINY,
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
            /// Remove redundant encodings.
            pub const fn canonical(self) -> Self {
                Self::encode(self.fields())
            }
            /// Test for a canonical encoding.
            pub const fn is_canonical(self) -> bool {
                self.0.const_eq(&self.canonical().0)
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
            const MATH: Math<layout!($storage), { layout!(count $storage) }> = Math::NEW;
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
            /// Smallest quantum exponent.
            const ETINY: i64 = <layout!($storage) as kernel::Layout<_>>::LOW;
            /// Largest quantum exponent.
            const ETOP: i64 = <layout!($storage) as kernel::Layout<_>>::HIGH;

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
                Self::ETOP,
            ));

            /// Most negative finite number.
            pub const MIN: Self = Self::MAX.with_sign(true);

            /// Smallest positive normal number.
            pub const MIN_POSITIVE: Self = Self::encode(Decoded::finite(
                false,
                10u128.pow($p - 1),
                Self::ETINY,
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
    ($bid:ident, $dpd:ident, $word:ident, $p:literal, $emax:literal, $ctx:ident) => {
        interchange! {
            name = $bid, encoding = "BID", dpd = false,
            storage = $word,
            digits = $p, emax = $emax, context = $ctx,
        }

        interchange! {
            name = $dpd, encoding = "DPD", dpd = true,
            storage = $word,
            digits = $p, emax = $emax, context = $ctx,
        }

        impl $bid {
            #[cfg_attr(not(debug_assertions), inline(always))]
            pub(crate) const fn add_impl(self, b: Self, mode: Rounding) -> (Self, Status) {
                numeric!(@same_sum $word, self, b, false, mode)
            }

            #[cfg_attr(not(debug_assertions), inline(always))]
            pub(crate) const fn sub_impl(self, b: Self, mode: Rounding) -> (Self, Status) {
                numeric!(@same_sum $word, self, b, true, mode)
            }

            #[cfg_attr(not(debug_assertions), inline(always))]
            pub(crate) const fn mul_impl(self, b: Self, mode: Rounding) -> (Self, Status) {
                numeric!(@same_product $word, self, b, mode)
            }

            #[cfg_attr(not(debug_assertions), inline(always))]
            pub(crate) fn div_impl(self, b: Self, mode: Rounding) -> (Self, Status) {
                layout!(divide $word, Self, self, b, mode)
            }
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
