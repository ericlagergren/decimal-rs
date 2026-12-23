//! Queries and rounding shared across representations.

use core::cmp::Ordering;

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalArithmetic,
    DecimalConvert, DecimalOperand, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32,
    Fixed64, Fixed96, Fixed128, Fixed256, Kind, Numeric, Rounding, Scaled96, Scaled128, Scaled256,
    Status,
    bounded::{Value, Wide},
    interchange::Decoded,
};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal};

/// Inspect a number without changing its precision.
pub trait DecimalClassify: DecimalOperand + PartialOrd + Sized {
    /// True for negative values, including negative zero where supported.
    fn is_sign_negative(&self) -> bool;
    /// True for numbers other than infinities and NaNs.
    fn is_finite(&self) -> bool;
    /// True for either infinity.
    fn is_infinite(&self) -> bool;
    /// True for quiet or signaling NaNs.
    fn is_nan(&self) -> bool;
    /// True for a signaling NaN.
    fn is_signaling(&self) -> bool;
    /// True for either sign of zero.
    fn is_zero(&self) -> bool;
    /// True for finite numbers with no fractional part.
    fn is_integer(&self) -> bool;
    /// Decimal exponent of the least significant stored digit of a finite number.
    fn exponent(&self) -> i64;
    /// Number of coefficient digits, counting zero as one digit.
    fn precision(&self) -> usize;
    /// Exponent of the leading digit of a finite number.
    fn adjusted(&self) -> i64 {
        self.exponent() + self.precision() as i64 - 1
    }

    /// Whether two values have equal exponents or are both infinities or both NaNs.
    fn same_quantum(&self, other: &Self) -> bool {
        if self.is_finite() {
            other.is_finite() && self.exponent() == other.exponent()
        } else {
            (self.is_nan() && other.is_nan()) || (self.is_infinite() && other.is_infinite())
        }
    }

    /// Order representations, distinguishing signs, quantum and diagnostic digits.
    fn total_cmp(&self, other: &Self) -> Ordering;
    /// Order representations ignoring the signs.
    fn total_cmp_abs(&self, other: &Self) -> Ordering;
}

/// Rounding to a decimal place or to a whole number.
pub trait DecimalRound: DecimalClassify {
    /// Round to `scale` fractional places. Negative scales select tens,
    /// hundreds and so on. A fixed scale retains its storage quantum.
    ///
    /// # Errors
    ///
    /// Fixed-point values reject a result outside the coefficient range.
    /// Floating formats return NaN for an impossible quantum.
    fn try_quantize(&self, scale: i64, mode: Rounding) -> Result<Self, ConversionError>;

    /// Multiply by ten to an integer power, rounding only at the destination.
    ///
    /// # Errors
    ///
    /// Fixed-point results must fit the coefficient and storage scale.
    fn try_scaleb(&self, power: i32, mode: Rounding) -> Result<Self, ConversionError>;

    /// Round to an integer in the requested direction.
    ///
    /// # Errors
    ///
    /// The rounded integer may exceed the fixed-point range.
    fn try_round_to_int(&self, mode: Rounding) -> Result<Self, ConversionError>;

    /// Greatest integer at most this value.
    ///
    /// # Errors
    ///
    /// The integer may be below the fixed-point minimum.
    fn try_floor(&self) -> Result<Self, ConversionError> {
        self.try_round_to_int(Rounding::Floor)
    }

    /// Least integer at least this value.
    ///
    /// # Errors
    ///
    /// The integer may exceed the fixed-point maximum.
    fn try_ceil(&self) -> Result<Self, ConversionError> {
        self.try_round_to_int(Rounding::Ceiling)
    }

    /// Discard the fractional part toward zero.
    ///
    /// # Errors
    ///
    /// Propagates errors from the destination's integral conversion.
    fn try_trunc(&self) -> Result<Self, ConversionError> {
        self.try_round_to_int(Rounding::Down)
    }
}

/// Adjacent representable floating-point numbers. Arbitrary precision
/// uses the default context. Use a context directly for other precisions.
pub trait DecimalFloat: DecimalRound {
    /// Next value toward positive infinity.
    fn next_up(&self) -> Self;
    /// Next value toward negative infinity.
    fn next_down(&self) -> Self;
    /// Step toward the target, copying its sign on numerical equality.
    fn next_toward(&self, target: &Self) -> Self;
}

/// Native storage and canonical interchange for IEEE decimal words.
///
/// The native byte and bit methods preserve all encodings, even redundant
/// ones. Explicit BID and DPD methods return canonical encodings. This
/// trait is sealed so equal word types imply equal precision and range.
///
/// ```
/// use decimal::{Bid64, DecimalEncoding, Dpd64};
///
/// fn wire<T: DecimalEncoding>(x: T) -> T::Bits {
///     x.to_dpd_bits()
/// }
/// assert_eq!(wire(Bid64::ONE), wire(Dpd64::ONE));
/// ```
pub trait DecimalEncoding: crate::interchange::Sealed + Copy {
    /// Native unsigned interchange word.
    type Bits: Copy + Eq;
    /// Byte array the same size as the interchange word.
    type Bytes: Copy + Eq + AsRef<[u8]>;
    /// Construct from native bits, preserving redundant encodings.
    fn from_bits(bits: Self::Bits) -> Self;
    /// Return the original native word.
    fn to_bits(self) -> Self::Bits;
    /// Read a big-endian native word.
    fn from_be_bytes(bytes: Self::Bytes) -> Self;
    /// Return the native word in big-endian order.
    fn to_be_bytes(self) -> Self::Bytes;
    /// Read a little-endian native word.
    fn from_le_bytes(bytes: Self::Bytes) -> Self;
    /// Return the native word in little-endian order.
    fn to_le_bytes(self) -> Self::Bytes;
    /// Decode a BID word and canonicalize it.
    fn from_bid_bits(bits: Self::Bits) -> Self;
    /// Encode as canonical BID.
    fn to_bid_bits(self) -> Self::Bits;
    /// Decode a DPD word and canonicalize it.
    fn from_dpd_bits(bits: Self::Bits) -> Self;
    /// Encode as canonical DPD.
    fn to_dpd_bits(self) -> Self::Bits;
    /// Remove redundant encodings, preserving sign and quantum.
    fn canonical(self) -> Self;
    /// True if the native word already has its canonical encoding.
    fn is_canonical(self) -> bool;
}

/// Arithmetic with explicit IEEE rounding and conditions. Operands can
/// use either encoding of the same width. The receiver determines the
/// result encoding. Each operand is decoded directly into the shared kernel.
///
/// ```
/// use decimal::{Bid64, DecimalInterchange, Rounding, Status};
///
/// fn divide<T: DecimalInterchange>(x: T, y: T) -> (T, Status) {
///     x.div_round(y, Rounding::Floor)
/// }
/// let (_, flags) = divide(Bid64::ONE, Bid64::ZERO);
/// assert_eq!(flags, Status::DIVISION_BY_ZERO);
/// ```
pub trait DecimalInterchange:
    DecimalFloat + DecimalArithmetic + DecimalConvert + DecimalEncoding + crate::DecimalFused
{
    /// Number of significant decimal digits.
    const DIGITS: usize;
    /// Minimum normal adjusted exponent.
    const EMIN: i64;
    /// Maximum finite adjusted exponent.
    const EMAX: i64;
    /// Largest canonical finite coefficient.
    const MAX_COEFFICIENT: Self::Bits;
    /// Positive zero with exponent zero.
    const ZERO: Self;
    /// One with exponent zero.
    const ONE: Self;
    /// Most negative finite value.
    const MIN: Self;
    /// Largest finite value.
    const MAX: Self;
    /// Distance from one to its successor.
    const EPSILON: Self;
    /// Least positive normal number.
    const MIN_POSITIVE: Self;
    /// Least positive subnormal number.
    const MIN_POSITIVE_SUBNORMAL: Self;
    /// Positive infinity.
    const INFINITY: Self;
    /// Negative infinity.
    const NEG_INFINITY: Self;
    /// Quiet NaN.
    const NAN: Self;
    /// Signaling NaN.
    const SNAN: Self;
    /// Round to this format, returning the IEEE conditions raised.
    ///
    /// # Errors
    ///
    /// Rejects an operand with no usable representation.
    fn try_from_with_status(
        x: &impl DecimalOperand,
        mode: Rounding,
    ) -> Result<(Self, Status), ConversionError>;
    /// Parse with an explicit rounding mode and observable flags.
    ///
    /// # Errors
    ///
    /// Rejects malformed input and unsupported exponents or payloads.
    fn parse_round(s: &str, mode: Rounding) -> Result<(Self, Status), crate::ParseError>;
    /// Parse an exact numerical value.
    ///
    /// # Errors
    ///
    /// Rejects invalid input, overflow and inexact values.
    fn parse_exact(s: &str) -> Result<Self, ConversionError>;
    /// Parse while preserving both value and exponent.
    ///
    /// # Errors
    ///
    /// Also rejects exact adjustments to the exponent.
    fn parse_quantum(s: &str) -> Result<Self, ConversionError>;
    /// Addition with rounding and flags.
    fn add_round(
        self,
        b: impl DecimalEncoding<Bits = Self::Bits>,
        mode: Rounding,
    ) -> (Self, Status);
    /// Subtraction with rounding and flags.
    fn sub_round(
        self,
        b: impl DecimalEncoding<Bits = Self::Bits>,
        mode: Rounding,
    ) -> (Self, Status);
    /// Multiplication with rounding and flags.
    fn mul_round(
        self,
        b: impl DecimalEncoding<Bits = Self::Bits>,
        mode: Rounding,
    ) -> (Self, Status);
    /// Division with rounding and flags.
    fn div_round(
        self,
        b: impl DecimalEncoding<Bits = Self::Bits>,
        mode: Rounding,
    ) -> (Self, Status);
    /// Truncating remainder with flags.
    fn rem_round(
        self,
        b: impl DecimalEncoding<Bits = Self::Bits>,
        mode: Rounding,
    ) -> (Self, Status);
    /// Square root with rounding and flags.
    fn sqrt_round(self, mode: Rounding) -> (Self, Status);
    /// Fused multiply-add with rounding and flags.
    fn mul_add_round(
        self,
        b: impl DecimalEncoding<Bits = Self::Bits>,
        c: impl DecimalEncoding<Bits = Self::Bits>,
        mode: Rounding,
    ) -> (Self, Status);
    /// Compute `self * b + c * d` with one rounding and flags.
    fn mul_add_mul_round(
        self,
        b: impl DecimalEncoding<Bits = Self::Bits>,
        c: impl DecimalEncoding<Bits = Self::Bits>,
        d: impl DecimalEncoding<Bits = Self::Bits>,
        mode: Rounding,
    ) -> (Self, Status);
    /// Compute `self * b - c * d` with one rounding and flags.
    fn mul_sub_mul_round(
        self,
        b: impl DecimalEncoding<Bits = Self::Bits>,
        c: impl DecimalEncoding<Bits = Self::Bits>,
        d: impl DecimalEncoding<Bits = Self::Bits>,
        mode: Rounding,
    ) -> (Self, Status);
    /// Adjust the decimal exponent with rounding and flags.
    fn scaleb_round(self, power: i32, mode: Rounding) -> (Self, Status);
    /// Round to a fixed number of fractional places.
    fn quantize_round(self, scale: i64, mode: Rounding) -> (Self, Status);
    /// Round to a whole number with flags.
    fn round_to_int(self, mode: Rounding) -> (Self, Status);
}

/// Operations for finite fixed-point numbers, including variable scale.
pub trait DecimalFixed:
    DecimalRound + DecimalArithmetic + crate::DecimalFused + Ord + Copy
{
    /// Number of fractional decimal places in this representation.
    fn scale(&self) -> i32;

    /// Fused multiply-add with explicit rounding.
    ///
    /// # Errors
    ///
    /// Rejects overflow after rounding.
    fn try_mul_add_round(
        &self,
        b: &Self,
        c: &Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError>;

    /// Square root with explicit rounding.
    ///
    /// # Errors
    ///
    /// Rejects negative operands and overflow.
    fn try_sqrt_round(&self, mode: Rounding) -> Result<Self, ConversionError>;

    /// Multiply and round once.
    ///
    /// # Errors
    ///
    /// Rejects overflow.
    fn try_mul_round(&self, rhs: &Self, mode: Rounding) -> Result<Self, ConversionError>;

    /// Divide and round once.
    ///
    /// # Errors
    ///
    /// Rejects overflow and zero divisors.
    fn try_div_round(&self, rhs: &Self, mode: Rounding) -> Result<Self, ConversionError>;
}

impl crate::interchange::Fields {
    /// Test the coefficient alone.
    fn zero_coefficient(self) -> bool {
        self.coeff.is_zero()
    }
}
impl Decoded {
    /// Test the coefficient alone.
    const fn zero_coefficient(self) -> bool {
        self.coeff == 0
    }
    /// Count significant digits, including a single zero.
    fn precision(self) -> usize {
        self.coeff.max(1).ilog10() as usize + 1
    }

    /// Test divisibility by the denominator without expanding a large power of ten.
    fn integer(self) -> bool {
        self.kind == Kind::Finite
            && (self.coeff == 0
                || self.exp >= 0
                || (-self.exp <= 38 && self.coeff.is_multiple_of(10u128.pow((-self.exp) as u32))))
    }

    /// Drop places to the right of the requested exponent. The caller handles
    /// finer scales and performs the final range check.
    pub(crate) fn round_to(self, e: i64, r: Rounding) -> (Value, bool) {
        let (mut q, lost, half) = self.wide().cut(e.saturating_sub(self.exp));
        if lost && r.increment(self.neg, (q % Wide::from(10)).wrapping_to(), half) {
            q += Wide::ONE;
        }
        (Value::new(self.neg, q, e), lost)
    }
}

/// Implement queries on the unpacked representation shared by all word types.
macro_rules! classify {
    ($t:ident $(<$s:ident>)?) => {
        impl$(<const $s: i16>)? DecimalClassify for $t$(<$s>)? {
            fn is_sign_negative(&self) -> bool {
                self.fields().neg
            }

            fn is_finite(&self) -> bool {
                self.fields().kind == Kind::Finite
            }

            fn is_infinite(&self) -> bool {
                self.fields().kind == Kind::Infinite
            }

            fn is_nan(&self) -> bool {
                self.fields().kind >= Kind::Quiet
            }

            fn is_signaling(&self) -> bool {
                self.fields().kind == Kind::Signaling
            }

            fn is_zero(&self) -> bool {
                let x = self.fields();
                x.kind == Kind::Finite && x.zero_coefficient()
            }

            fn precision(&self) -> usize {
                self.fields().precision()
            }

            fn exponent(&self) -> i64 {
                self.fields().exp
            }

            fn is_integer(&self) -> bool {
                self.fields().integer()
            }

            fn total_cmp(&self, b: &Self) -> Ordering {
                self.fields().total_cmp(b.fields())
            }

            fn total_cmp_abs(&self, b: &Self) -> Ordering {
                let abs = |x:&Self|{let mut v=x.fields();v.neg=false;v};
                abs(self).total_cmp(abs(b))
            }
        }
    };
}

/// Share the IEEE kernels between concrete and generic calls.
macro_rules! floating {
    ($t:ident, $bits:ty) => {
        classify!($t);
        impl DecimalEncoding for $t {
            type Bits = $bits;
            type Bytes = [u8; size_of::<$bits>()];

            fn from_bits(bits: Self::Bits) -> Self {
                Self::from_bits(bits)
            }

            fn to_bits(self) -> Self::Bits {
                self.to_bits()
            }

            fn from_be_bytes(bytes: Self::Bytes) -> Self {
                Self::from_be_bytes(bytes)
            }

            fn to_be_bytes(self) -> Self::Bytes {
                self.to_be_bytes()
            }

            fn from_le_bytes(bytes: Self::Bytes) -> Self {
                Self::from_le_bytes(bytes)
            }

            fn to_le_bytes(self) -> Self::Bytes {
                self.to_le_bytes()
            }

            fn from_bid_bits(bits: Self::Bits) -> Self {
                Self::from_bid_bits(bits)
            }

            fn to_bid_bits(self) -> Self::Bits {
                self.to_bid_bits()
            }

            fn from_dpd_bits(bits: Self::Bits) -> Self {
                Self::from_dpd_bits(bits)
            }

            fn to_dpd_bits(self) -> Self::Bits {
                self.to_dpd_bits()
            }

            fn canonical(self) -> Self {
                self.canonical()
            }

            fn is_canonical(self) -> bool {
                self.is_canonical()
            }
        }

        impl DecimalInterchange for $t {
            const DIGITS: usize = $t::DIGITS;
            const EMIN: i64 = $t::EMIN;
            const EMAX: i64 = $t::EMAX;
            const MAX_COEFFICIENT: Self::Bits = $t::MAX_COEFFICIENT;
            const ZERO: Self = $t::ZERO;
            const ONE: Self = $t::ONE;
            const MIN: Self = $t::MIN;
            const MAX: Self = $t::MAX;
            const EPSILON: Self = $t::EPSILON;
            const MIN_POSITIVE: Self = $t::MIN_POSITIVE;
            const MIN_POSITIVE_SUBNORMAL: Self = $t::MIN_POSITIVE_SUBNORMAL;
            const INFINITY: Self = $t::INFINITY;
            const NEG_INFINITY: Self = $t::NEG_INFINITY;
            const NAN: Self = $t::NAN;
            const SNAN: Self = $t::SNAN;

            fn try_from_with_status(
                x: &impl DecimalOperand,
                mode: Rounding,
            ) -> Result<(Self, Status), ConversionError> {
                Self::try_from_with_status(x, mode)
            }

            fn parse_round(s: &str, mode: Rounding) -> Result<(Self, Status), crate::ParseError> {
                Self::parse_round(s, mode)
            }
            fn parse_exact(s: &str) -> Result<Self, ConversionError> {
                Self::parse_exact(s)
            }
            fn parse_quantum(s: &str) -> Result<Self, ConversionError> {
                Self::parse_quantum(s)
            }

            fn add_round(
                self,
                b: impl DecimalEncoding<Bits = Self::Bits>,
                mode: Rounding,
            ) -> (Self, Status) {
                self.add_round(b, mode)
            }

            fn sub_round(
                self,
                b: impl DecimalEncoding<Bits = Self::Bits>,
                mode: Rounding,
            ) -> (Self, Status) {
                self.sub_round(b, mode)
            }

            fn mul_round(
                self,
                b: impl DecimalEncoding<Bits = Self::Bits>,
                mode: Rounding,
            ) -> (Self, Status) {
                self.mul_round(b, mode)
            }

            fn div_round(
                self,
                b: impl DecimalEncoding<Bits = Self::Bits>,
                mode: Rounding,
            ) -> (Self, Status) {
                self.div_round(b, mode)
            }

            fn rem_round(
                self,
                b: impl DecimalEncoding<Bits = Self::Bits>,
                mode: Rounding,
            ) -> (Self, Status) {
                self.rem_round(b, mode)
            }

            fn sqrt_round(self, mode: Rounding) -> (Self, Status) {
                self.sqrt_round(mode)
            }

            fn mul_add_round(
                self,
                b: impl DecimalEncoding<Bits = Self::Bits>,
                c: impl DecimalEncoding<Bits = Self::Bits>,
                mode: Rounding,
            ) -> (Self, Status) {
                self.mul_add_round(b, c, mode)
            }

            fn mul_add_mul_round(
                self,
                b: impl DecimalEncoding<Bits = Self::Bits>,
                c: impl DecimalEncoding<Bits = Self::Bits>,
                d: impl DecimalEncoding<Bits = Self::Bits>,
                mode: Rounding,
            ) -> (Self, Status) {
                self.mul_add_mul_round(b, c, d, mode)
            }

            fn mul_sub_mul_round(
                self,
                b: impl DecimalEncoding<Bits = Self::Bits>,
                c: impl DecimalEncoding<Bits = Self::Bits>,
                d: impl DecimalEncoding<Bits = Self::Bits>,
                mode: Rounding,
            ) -> (Self, Status) {
                self.mul_sub_mul_round(b, c, d, mode)
            }

            fn scaleb_round(self, power: i32, mode: Rounding) -> (Self, Status) {
                self.scaleb_round(power, mode)
            }

            fn quantize_round(self, scale: i64, mode: Rounding) -> (Self, Status) {
                self.quantize_round(scale, mode)
            }

            fn round_to_int(self, mode: Rounding) -> (Self, Status) {
                self.round_to_int(mode)
            }
        }
        impl DecimalRound for $t {
            fn try_quantize(&self, scale: i64, mode: Rounding) -> Result<Self, ConversionError> {
                Ok(self.quantize_round(scale, mode).0)
            }

            fn try_scaleb(&self, power: i32, mode: Rounding) -> Result<Self, ConversionError> {
                Ok(self.scaleb_round(power, mode).0)
            }

            fn try_round_to_int(&self, mode: Rounding) -> Result<Self, ConversionError> {
                Ok(self.round_to_int(mode).0)
            }
        }
        impl DecimalFloat for $t {
            fn next_up(&self) -> Self {
                Self::next_up(*self)
            }

            fn next_down(&self) -> Self {
                Self::next_down(*self)
            }

            fn next_toward(&self, b: &Self) -> Self {
                Self::next_toward(*self, *b)
            }
        }
    };
}

floating!(Bid32, u32);
floating!(Bid64, u64);
floating!(Bid96, crate::Bits96);
floating!(Bid128, u128);
floating!(Bid256, crate::Bits256);
floating!(Dpd32, u32);
floating!(Dpd64, u64);
floating!(Dpd96, crate::Bits96);
floating!(Dpd128, u128);
floating!(Dpd256, crate::Bits256);

/// Fixed scales cannot gain precision by appending zeros. A .NET
/// decimal may append zeros up to its requested scale and word limit.
macro_rules! fixed {
    (@quantize $this:ident, $scale:ident, $mode:ident, runtime) => {{
        let scale = i32::try_from($scale).map_err(|_| ConversionError::Range)?;
        $this.rescale(scale, $mode)
    }};
    (@quantize $this:ident, $scale:ident, $mode:ident, $limit:tt) => {{
        let x = $this.fields();
        let e = $scale.min(i64::from($limit)).saturating_neg();
        if e <= x.exp {
            if e == x.exp {
                return Ok(*$this);
            }
            let mut v = x.wide();
            v.m *= crate::bounded::ten((x.exp - e) as usize);
            v.e = e;
            return Self::fit(v, None);
        }
        let (v, _) = x.round_to(e, $mode);
        if e > 38 - i64::from($limit).min(0) && !v.m.is_zero() {
            return Err(ConversionError::Range);
        }
        Self::fit(v, None)
    }};
    ($t:ident $(<$s:ident>)?, $limit:tt, $mul:ident, $div:ident) => {
        classify!($t$(<$s>)?);
        impl$(<const $s: i16>)? DecimalRound for $t$(<$s>)? {
            fn try_scaleb(&self, power: i32, mode: Rounding) -> Result<Self, ConversionError> {
                let mut v = self.fields().wide();
                v.e += i64::from(power);
                Self::fit(v, Some(mode))
            }

            fn try_quantize(&self, scale: i64, mode: Rounding) -> Result<Self, ConversionError> {
                fixed!(@quantize self, scale, mode, $limit)
            }

            fn try_round_to_int(&self, mode: Rounding) -> Result<Self, ConversionError> {
                // Negative scales already represent integers. Forcing
                // scale zero could exceed a runtime coefficient's range.
                if self.fields().exp >= 0 {
                    return Ok(*self);
                }
                self.try_quantize(0, mode)
            }
        }

        impl$(<const $s: i16>)? $t$(<$s>)? {
            /// Square root, rounded to nearest with ties to even.
            ///
            /// # Errors
            ///
            /// Rejects negative values and unrepresentable results.
            #[inline]
            pub const fn try_sqrt(&self) -> Result<Self, ConversionError> {
                self.try_sqrt_round(Rounding::HalfEven)
            }

            /// Square root in the requested rounding direction.
            ///
            /// # Errors
            ///
            /// Rejects negative values and unrepresentable results.
            pub const fn try_sqrt_round(&self, mode: Rounding) -> Result<Self, ConversionError> {
                let x = self.fields();
                if x.neg && x.coeff != 0 {
                    return Err(ConversionError::NonFinite);
                }
                // Only the const-scale types have a predetermined output quantum.
                $(
                    if $s >= 0
                        && let Some(d) = 10u128.checked_pow($s as u32)
                        && let Some(m) = x.coeff.checked_mul(d)
                    {
                        return Self::rounded_root(m, mode);
                    }
                )?
                Self::fit(x.wide().sqrt(40), Some(mode))
            }
        }

        impl$(<const $s: i16>)? DecimalFixed for $t$(<$s>)? {
            fn scale(&self) -> i32 {
                (-self.fields().exp) as i32
            }

            fn try_mul_add_round(
                &self,
                b: &Self,
                c: &Self,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                $(
                    if $s >= 0
                        && let Some(d) = 10i128.checked_pow($s as u32)
                    {
                        return self.scaled_fma(*b, *c, d, mode);
                    }
                )?
                let v = Value::product(self.fields(), b.fields())
                    .sum(c.fields().wide(), mode == Rounding::Floor);
                Self::fit(v, Some(mode))
            }

            fn try_sqrt_round(&self, mode: Rounding) -> Result<Self, ConversionError> {
                Self::try_sqrt_round(self, mode)
            }

            fn try_mul_round(&self, b: &Self, mode: Rounding) -> Result<Self, ConversionError> {
                self.$mul(*b, mode)
            }

            fn try_div_round(&self, b: &Self, mode: Rounding) -> Result<Self, ConversionError> {
                self.$div(*b, mode)
            }
        }
    };
}

fixed!(Fixed32<S>, S, checked_mul, checked_div);
fixed!(Scaled96, runtime, checked_mul, checked_div);
fixed!(Scaled128, runtime, checked_mul, checked_div);
fixed!(Compact64, runtime, checked_mul, checked_div);
fixed!(Fixed64<S>, S, checked_mul, checked_div);
fixed!(Fixed96<S>, S, checked_mul, checked_div);
fixed!(Fixed128<S>, S, checked_mul, checked_div);
fixed!(DotNetDecimal, 28u8, checked_mul_round, checked_div_round);

#[cfg(feature = "alloc")]
impl DecimalClassify for Decimal {
    fn is_sign_negative(&self) -> bool {
        self.neg
    }

    fn is_finite(&self) -> bool {
        self.is_finite()
    }

    fn is_infinite(&self) -> bool {
        self.is_infinite()
    }

    fn is_nan(&self) -> bool {
        self.is_nan()
    }

    fn is_signaling(&self) -> bool {
        self.is_signaling()
    }

    fn is_zero(&self) -> bool {
        self.is_zero()
    }

    fn is_integer(&self) -> bool {
        self.is_integer()
    }

    fn exponent(&self) -> i64 {
        self.exp
    }

    fn precision(&self) -> usize {
        self.precision()
    }

    fn total_cmp(&self, other: &Self) -> Ordering {
        self.total_cmp(other)
    }

    fn total_cmp_abs(&self, other: &Self) -> Ordering {
        self.total_cmp_abs(other)
    }
}

#[cfg(feature = "alloc")]
impl DecimalRound for Decimal {
    fn try_scaleb(&self, power: i32, mode: Rounding) -> Result<Self, ConversionError> {
        let mut ctx = Context::UNLIMITED.with_rounding(mode);
        Ok(ctx.scaleb(self, &Decimal::from(power)))
    }

    fn try_quantize(&self, scale: i64, mode: Rounding) -> Result<Self, ConversionError> {
        let mut ctx = Context::DEFAULT.with_rounding(mode);
        ctx.p = crate::MAX_PRECISION;
        Ok(ctx.quantize(self, scale))
    }

    fn try_round_to_int(&self, mode: Rounding) -> Result<Self, ConversionError> {
        Ok(Context::DEFAULT.with_rounding(mode).round_to_int(self))
    }
}

#[cfg(feature = "alloc")]
impl DecimalFloat for Decimal {
    fn next_up(&self) -> Self {
        let mut ctx = Context::DEFAULT;
        ctx.next_plus(self)
    }

    fn next_down(&self) -> Self {
        let mut ctx = Context::DEFAULT;
        ctx.next_minus(self)
    }

    fn next_toward(&self, b: &Self) -> Self {
        let mut ctx = Context::DEFAULT;
        ctx.next_toward(self, b)
    }
}

impl<const S: i16> Fixed256<S> {
    /// Both operands have the same scale.
    fn cmp_abs(self, b: Self) -> Ordering {
        self.fields().m.cmp(&b.fields().m)
    }
}
/// Both wide representations use full-width terms throughout.
macro_rules! wide_fixed {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?) => {
        impl$(<$(const $s: i16),+>)? DecimalClassify for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn is_sign_negative(&self) -> bool {
                Self::is_sign_negative(*self)
            }

            fn is_finite(&self) -> bool {
                true
            }

            fn is_infinite(&self) -> bool {
                false
            }

            fn is_nan(&self) -> bool {
                false
            }

            fn is_signaling(&self) -> bool {
                false
            }

            fn is_zero(&self) -> bool {
                *self == Self::ZERO
            }

            fn is_integer(&self) -> bool {
                self.fields().e >= 0 || !self.fields().cut(-self.fields().e).1
            }

            fn exponent(&self) -> i64 {
                self.fields().e
            }

            fn precision(&self) -> usize {
                crate::bounded::digits(self.fields().m) as usize
            }

            fn total_cmp(&self, other: &Self) -> Ordering {
                self.cmp(other)
            }

            fn total_cmp_abs(&self, other: &Self) -> Ordering {
                self.cmp_abs(*other)
            }
        }

        impl$(<$(const $s: i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Square root, rounded to nearest with ties to even.
            ///
            /// # Errors
            ///
            /// Rejects negative values and unrepresentable results.
            #[inline]
            pub const fn try_sqrt(&self) -> Result<Self, ConversionError> {
                self.try_sqrt_round(Rounding::HalfEven)
            }

            /// Square root in the requested rounding direction.
            ///
            /// # Errors
            ///
            /// Rejects negative values and unrepresentable results.
            pub const fn try_sqrt_round(&self, mode: Rounding) -> Result<Self, ConversionError> {
                if Self::is_sign_negative(*self) {
                    return Err(ConversionError::NonFinite);
                }
                Self::fit(self.fields().sqrt(77), Some(mode))
            }
        }

        impl$(<$(const $s: i16),+>)? DecimalFixed for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn scale(&self) -> i32 {
                (-self.fields().e) as i32
            }

            fn try_mul_round(&self, b: &Self, mode: Rounding) -> Result<Self, ConversionError> {
                self.checked_mul(*b, mode)
            }

            fn try_div_round(&self, b: &Self, mode: Rounding) -> Result<Self, ConversionError> {
                self.checked_div(*b, mode)
            }

            fn try_mul_add_round(
                &self,
                b: &Self,
                c: &Self,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                self.checked_mul_add(*b, *c, mode)
            }

            fn try_sqrt_round(&self, mode: Rounding) -> Result<Self, ConversionError> {
                Self::try_sqrt_round(self, mode)
            }
        }
    };
}
wide_fixed!(Fixed256<S>);
wide_fixed!(Numeric<P,S> where P);
wide_fixed!(Scaled256);

impl DecimalRound for Scaled256 {
    fn try_scaleb(&self, power: i32, mode: Rounding) -> Result<Self, ConversionError> {
        let mut v = self.fields();
        v.e += i64::from(power);
        Self::fit(v, Some(mode))
    }
    fn try_quantize(&self, scale: i64, mode: Rounding) -> Result<Self, ConversionError> {
        self.rescale(
            i32::try_from(scale).map_err(|_| ConversionError::Range)?,
            mode,
        )
    }
    fn try_round_to_int(&self, mode: Rounding) -> Result<Self, ConversionError> {
        if self.scale() <= 0 {
            Ok(*self)
        } else {
            self.rescale(0, mode)
        }
    }
}

impl<const S: i16> DecimalRound for Fixed256<S> {
    fn try_scaleb(&self, power: i32, mode: Rounding) -> Result<Self, ConversionError> {
        let mut v = self.fields();
        v.e += i64::from(power);
        Self::fit(v, Some(mode))
    }

    fn try_quantize(&self, scale: i64, mode: Rounding) -> Result<Self, ConversionError> {
        let cut = i64::from(S).saturating_sub(scale);
        if cut <= 0 {
            return Ok(*self);
        }
        let v = self.fields();
        let (mut q, lost, half) = v.cut(cut);
        if lost && mode.increment(v.neg, (q % Wide::from(10)).wrapping_to(), half) {
            q += Wide::ONE;
        }
        if q.is_zero() {
            return Ok(Self::ZERO);
        }
        if cut > 76 {
            return Err(ConversionError::Range);
        }
        Self::fit(Value::new(v.neg, q, v.e + cut), None)
    }

    fn try_round_to_int(&self, mode: Rounding) -> Result<Self, ConversionError> {
        self.try_quantize(0, mode)
    }
}
