//! IEEE decimal interchange arithmetic. Each word type selects its
//! codec at compile time. The kernels see the same unpacked fields, so
//! neither representation passes through the other during arithmetic.

use core::{cmp::Ordering, fmt, ops, str::FromStr};

pub(crate) use self::encoding::Decoded;
use self::encoding::Format;
#[cfg(feature = "alloc")]
use crate::{Context, Decimal};
use crate::{
    ConversionError, DecimalEncoding, DecimalOperand, Kind, ParseError, Rounding, Status,
    limbs::Term, literal,
};

mod wide;
pub use wide::Bits256;
pub(crate) use wide::Fields;
mod arithmetic;
mod bits96;
pub use bits96::Bits96;

/// Const conversions between a native word and the arithmetic scratch integer.
macro_rules! widen {
    (Bits96,$x:expr) => {
        ($x).to_u128()
    };
    ($storage:ident,$x:expr) => {
        ($x) as u128
    };
}
/// All callers supply an encoding masked to the declared width.
macro_rules! narrow {
    (Bits96,$x:expr) => {
        Bits96::low($x)
    };
    ($storage:ident,$x:expr) => {
        ($x) as $storage
    };
}

/// Layout and limb conversions of each storage word.
macro_rules! layout {
    (u32) => { kernel::K32 };
    (u64) => { kernel::K64 };
    (Bits96) => { kernel::K96 };
    (u128) => { kernel::K128 };
    (Bits256) => { kernel::K256 };
    // Decimal128 has a faster division specialized for two limbs, which is
    // also proved correct.
    (divide u128, $t:ident, $a:expr, $b:expr, $r:expr) => {
        $t::result($t::FORMAT.divide($a.fields(), $t::operand($b), $r))
    };
    (divide $storage:ident, $t:ident, $a:expr, $b:expr, $r:expr) => {{
        if let Some(z) = kernel::quotient::<layout!($storage), _>($a.tagged(), $t::tag($b), $r) {
            return $t::native(z);
        }
        $a.rare_quotient($t::raw($b), $r)
    }};
    // The reciprocal path wins for both short and full coefficients on
    // x86-64. On AArch64 the generic kernel wins for short coefficients.
    (same_divide u128, $t:ident, $a:expr, $b:expr, $r:expr) => {{
        if cfg!(target_arch = "x86_64") {
            $t::result($t::FORMAT.divide($a.fields(), $b.fields(), $r))
        } else {
            layout!(portable_divide u128, $t, $a, $b, $r)
        }
    }};
    (same_divide $storage:ident, $t:ident, $a:expr, $b:expr, $r:expr) => {
        layout!(portable_divide $storage, $t, $a, $b, $r)
    };
    (portable_divide $storage:ident, $t:ident, $a:expr, $b:expr, $r:expr) => {{
        if let Some(z) = kernel::quotient::<layout!($storage), _>($a.tagged(), $b.tagged(), $r) {
            $t::native(z)
        } else {
            $a.rare_quotient($b.tag_bits(), $r)
        }
    }};
    (count u32) => { 1 };
    (count u64) => { 1 };
    (count Bits96) => { 2 };
    (count u128) => { 2 };
    (count Bits256) => { 4 };
    (split Bits256, $x:expr) => { $x.into_limbs() };
    (split $storage:ident, $x:expr) => { layout!(low count $storage, widen!($storage, $x)) };
    (low count u32, $x:expr) => { [$x as u64] };
    (low count u64, $x:expr) => { [$x as u64] };
    (low count $storage:ident, $x:expr) => {{
        let n = $x;
        [n as u64, (n >> 64) as u64]
    }};
    (join u32, $x:expr) => {{ let [a] = $x; a as u32 }};
    (join u64, $x:expr) => {{ let [a] = $x; a }};
    (join Bits256, $x:expr) => { Bits256::from_limbs($x) };
    (join $storage:ident, $x:expr) => {{
        let [a, b] = $x;
        narrow!($storage, a as u128 | (b as u128) << 64)
    }};
}

mod divide;
mod encoding;
mod fast;
mod finish;
mod kernel;
#[cfg(feature = "alloc")]
pub(crate) use kernel::{double, quad};
mod narrow;
pub(crate) use narrow::split_group;
mod reciprocal;
mod reductions;
pub use reductions::{Accumulate, BorrowedDot, BorrowedSum, ExactDot, ExactSum};
mod rounding;
mod terms;
mod transcendental;
pub use transcendental::{DecimalExpRound, DecimalHyperbolicRound, DecimalTrigRound};

/// Only the IEEE word types may feed decoded fields directly to the
/// format kernels. They must satisfy the coefficient and exponent bounds.
pub trait Sealed: Sized {
    /// Whether the native coefficient uses declets.
    const DPD: bool;
    /// Decode into the carrier shared by every width.
    #[doc(hidden)]
    fn unpack(self) -> Fields;
    /// Encode fields that already satisfy this format's bounds.
    #[doc(hidden)]
    fn pack(x: Fields) -> Self;
}

impl Fields {
    /// Preserve every payload digit after checking the destination bound.
    const fn diagnostic(x: Self) -> Self {
        x
    }
}
impl Decoded {
    /// The destination payload bound guarantees at most 33 digits.
    const fn diagnostic(x: Fields) -> Self {
        let [lo, hi, ..] = x.coeff.into_limbs();
        Self {
            neg: x.neg,
            kind: x.kind,
            exp: 0,
            coeff: lo as u128 | ((hi as u128) << 64),
        }
    }

    /// Display using the compact formatter.
    fn display(self, f: &mut fmt::Formatter<'_>, _: Option<char>) -> fmt::Result {
        literal::display(self, f, false)
    }
}
/// Numeric API shared by both coefficient widths and encodings.
macro_rules! numeric {
    ($name:ident,$storage:ident,$fields:ident,$p:literal,$ctx:ident) => {
        impl $name {
            /// Compares representations using the decimal total order.
            pub const fn total_cmp(&self, b: &Self) -> Ordering {
                if let Some(z) = kernel::total_order::<layout!($storage), _>(self.tagged(), b.tagged()) {
                    return z;
                }
                self.rare_total_order(*b)
            }

            /// Order representations ignoring their signs.
            pub const fn total_cmp_abs(&self, b: &Self) -> Ordering {
                self.abs().total_cmp(&b.abs())
            }

            /// Fused multiply-add, rounded once to nearest with ties to even.
            pub fn mul_add(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
            ) -> Self {
                self.mul_add_round(b, d, Rounding::HalfEven).0
            }

            /// Constructs from raw native bits, preserving noncanonical encodings.
            pub const fn from_bits(bits: $storage) -> Self {
                Self(bits)
            }

            /// Raw native interchange bits.
            pub const fn to_bits(self) -> $storage {
                self.0
            }

            /// Returns the raw native word in big-endian order.
            pub const fn to_be_bytes(self) -> [u8; size_of::<$storage>()] {
                self.0.to_be_bytes()
            }

            /// Returns the raw native word in little-endian order.
            pub const fn to_le_bytes(self) -> [u8; size_of::<$storage>()] {
                self.0.to_le_bytes()
            }

            /// Reads a big-endian native word without canonicalization.
            pub const fn from_be_bytes(bytes: [u8; size_of::<$storage>()]) -> Self {
                Self(<$storage>::from_be_bytes(bytes))
            }

            /// Reads a little-endian native word without canonicalization.
            pub const fn from_le_bytes(bytes: [u8; size_of::<$storage>()]) -> Self {
                Self(<$storage>::from_le_bytes(bytes))
            }

            #[cfg(feature = "alloc")]
            /// Packs one rounded result and propagates its arithmetic conditions.
            fn pack(x: &Decimal, flags: Status) -> (Self, Status) {
                // A correctly rounded result has at most Self::DIGITS digits. Fail closed
                // if a future kernel accidentally supplies a wide intermediate.
                match $fields::from_rounded(x) {
                    Some(fields) => (Self::encode(fields), flags),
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

            /// Round any decimal operand directly to this format and report
            /// IEEE conditions. Conversion preserves signaling NaNs and keeps
            /// the least significant digits of oversized diagnostic payloads.
            ///
            /// # Errors
            ///
            /// Returns [`ConversionError::Range`] when an external operand
            /// supplies no usable representation. IEEE overflow is a status.
            pub fn try_from_with_status(
                x: &impl DecimalOperand,
                mode: Rounding,
            ) -> Result<(Self, Status), ConversionError> {
                if let Some(mut v) = x.bounded() {
                    if v.kind != Kind::Finite {
                        if let Some(limit) = 10u128.checked_pow($p - 1) {
                            v.coeff %= limit;
                        }
                        return Ok((Self::encode(v.into()), Status::EMPTY));
                    }
                    return Ok(Self::reduction_round(v.wide(), mode));
                }
                if let Some(v) = x.wide_word() {
                    if v.kind == Kind::Finite {
                        return Ok(Self::reduction_round(v.wide(), mode));
                    }
                    let payload = v.wide().m % crate::bounded::ten($p - 1);
                    return Ok((
                        Self::encode($fields {
                            kind: v.kind,
                            neg: v.neg,
                            exp: 0,
                            coeff: payload.wrapping_to(),
                        }),
                        Status::EMPTY,
                    ));
                }
                if let Some(v) = crate::number::extended(x) {
                    return Ok(Self::reduction_round(v, mode));
                }
                #[cfg(feature = "alloc")]
                {
                    Ok(Self::round_from(x.as_decimal().as_ref(), mode))
                }
                #[cfg(not(feature = "alloc"))]
                {
                    Err(ConversionError::Range)
                }
            }

            /// Native bits and whether they are DPD.
            #[inline(always)]
            const fn tag_bits(self) -> ($storage, bool) {
                (self.to_bits(), <Self as Sealed>::DPD)
            }
            /// Sums that the shared kernel leaves to the general one. Keep
            /// this code and its stack frame out of the common path.
            #[cold]
            #[inline(never)]
            const fn rare_sum(
                self,
                b: ($storage, bool),
                sub: bool,
                mode: Rounding,
            ) -> (Self, Status) {
                let b = Self::unpack_word(b.0, b.1);
                Self::result(Self::FORMAT.const_sum(self.fields(), b, sub, mode))
            }
            /// Products that the shared kernel leaves to the general one.
            #[cold]
            #[inline(never)]
            const fn rare_product(self, b: ($storage, bool), mode: Rounding) -> (Self, Status) {
                let b = Self::unpack_word(b.0, b.1);
                Self::result(Self::FORMAT.const_product(self.fields(), b, None, mode))
            }
            /// Fused results that the shared kernel leaves to the general one.
            #[cold]
            #[inline(never)]
            const fn rare_fused(
                self,
                b: ($storage, bool),
                c: ($storage, bool),
                mode: Rounding,
            ) -> (Self, Status) {
                let (b, c) = (Self::unpack_word(b.0, b.1), Self::unpack_word(c.0, c.1));
                Self::result(Self::FORMAT.const_product(self.fields(), b, Some(c), mode))
            }
            /// Sums of two products that the shared kernel leaves to the
            /// general one.
            #[cold]
            #[inline(never)]
            const fn rare_products(
                self,
                [b, c, d]: [($storage, bool); 3],
                sub: bool,
                mode: Rounding,
            ) -> (Self, Status) {
                Self::result(Self::FORMAT.products(
                    [
                        self.fields(),
                        Self::unpack_word(b.0, b.1),
                        Self::unpack_word(c.0, c.1),
                        Self::unpack_word(d.0, d.1),
                    ],
                    sub,
                    mode,
                ))
            }
            /// Quotients that the shared kernel leaves to the general one.
            #[cold]
            #[inline(never)]
            const fn rare_quotient(self, b: ($storage, bool), mode: Rounding) -> (Self, Status) {
                let b = Self::unpack_word(b.0, b.1);
                Self::result(Self::FORMAT.const_divide(self.fields(), b, mode))
            }
            /// Square roots of infinities, NaNs and negative numbers.
            #[cold]
            #[inline(never)]
            const fn rare_sqrt(self, mode: Rounding) -> (Self, Status) {
                Self::result(Self::FORMAT.sqrt(self.fields(), mode))
            }
            /// Remainders that the shared kernel leaves to the general one,
            /// invalid results included.
            #[cold]
            #[inline(never)]
            fn rare_remainder(self, b: ($storage, bool), mode: Rounding) -> (Self, Status) {
                let b = Self::unpack_word(b.0, b.1);
                Self::result(Self::FORMAT.remainder(self.fields(), b, mode))
            }
            /// Total order with an infinity or a NaN.
            #[cold]
            #[inline(never)]
            const fn rare_total_order(self, b: Self) -> Ordering {
                self.fields().total_cmp(b.fields())
            }
            /// Scaled numbers that the shared kernel leaves to the general one.
            #[cold]
            #[inline(never)]
            const fn rare_scaleb(self, power: i32, mode: Rounding) -> (Self, Status) {
                let x = self.fields();
                if !matches!(x.kind, Kind::Finite) {
                    return self.round_to_int(mode);
                }
                let mut v = x.wide();
                v.e += power as i64;
                Self::result(Self::rare_rounding(v, mode))
            }
            /// Quantized numbers that the shared kernel leaves to the general
            /// one, invalid results included.
            #[cold]
            #[inline(never)]
            const fn rare_quantize(self, scale: i64, mode: Rounding) -> (Self, Status) {
                Self::result(Self::FORMAT.quantize(self.fields(), scale, mode))
            }
            /// Comparisons of products with an infinity or a NaN.
            #[cold]
            #[inline(never)]
            const fn rare_compare_products(
                self,
                [b, c, d]: [($storage, bool); 3],
            ) -> Option<Ordering> {
                Self::FORMAT.compare_products([
                    self.fields(),
                    Self::unpack_word(b.0, b.1),
                    Self::unpack_word(c.0, c.1),
                    Self::unpack_word(d.0, d.1),
                ])
            }
            /// Comparisons with an infinity or a NaN.
            #[cold]
            #[inline(never)]
            fn rare_compare(self, b: Self) -> Option<Ordering> {
                self.fields().compare(b.fields())
            }
            /// This word as an operand of the shared kernel.
            #[inline(always)]
            const fn tagged(self) -> kernel::Tagged<{ layout!(count $storage) }> {
                Self::limbs(self.to_bits(), <Self as Sealed>::DPD)
            }
            /// An operand in either encoding of the same width.
            #[inline(always)]
            fn tag<B: DecimalEncoding<Bits = $storage>>(
                b: B,
            ) -> kernel::Tagged<{ layout!(count $storage) }> {
                Self::limbs(b.to_bits(), B::DPD)
            }
            /// Bits of an operand in either encoding of the same width.
            #[inline(always)]
            fn raw<B: DecimalEncoding<Bits = $storage>>(b: B) -> ($storage, bool) {
                (b.to_bits(), B::DPD)
            }
            /// Native bits with their encoding, for the shared kernel.
            #[inline(always)]
            const fn limbs(x: $storage, dpd: bool) -> kernel::Tagged<{ layout!(count $storage) }> {
                (layout!(split $storage, x), dpd)
            }
            /// Wrap a result of the shared kernel.
            #[inline(always)]
            const fn native(
                (z, flags): ([u64; layout!(count $storage)], Status),
            ) -> (Self, Status) {
                (Self::from_bits(layout!(join $storage, z)), flags)
            }

            /// Same-encoding `add_round` with ties to even in constant expressions.
            pub const fn const_add(self, b: Self) -> Self {
                self.const_add_round(b, Rounding::HalfEven).0
            }
            /// Same-encoding `add_round` with explicit rounding and flags.
            pub const fn const_add_round(self, b: Self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::sum::<layout!($storage), _>(self.tagged(), b.tagged(), false, mode) {
                    return Self::native(z);
                }
                self.rare_sum(b.tag_bits(), false, mode)
            }

            /// Same-encoding `sub_round` with ties to even in constant expressions.
            pub const fn const_sub(self, b: Self) -> Self {
                self.const_sub_round(b, Rounding::HalfEven).0
            }
            /// Same-encoding `sub_round` with explicit rounding and flags.
            pub const fn const_sub_round(self, b: Self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::sum::<layout!($storage), _>(self.tagged(), b.tagged(), true, mode) {
                    return Self::native(z);
                }
                self.rare_sum(b.tag_bits(), true, mode)
            }

            /// Same-encoding `mul_round` with ties to even in constant expressions.
            pub const fn const_mul(self, b: Self) -> Self {
                self.const_mul_round(b, Rounding::HalfEven).0
            }
            /// Same-encoding `mul_round` with explicit rounding and flags.
            pub const fn const_mul_round(self, b: Self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::product::<layout!($storage), _>(self.tagged(), b.tagged(), mode) {
                    return Self::native(z);
                }
                self.rare_product(b.tag_bits(), mode)
            }

            /// Same-encoding `mul_add_round` with ties to even in constant expressions.
            pub const fn const_mul_add(self, b: Self, c: Self) -> Self {
                self.const_mul_add_round(b, c, Rounding::HalfEven).0
            }
            /// Same-encoding `mul_add_round` with explicit rounding and flags.
            pub const fn const_mul_add_round(
                self,
                b: Self,
                c: Self,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::fused::<layout!($storage), _>(self.tagged(), b.tagged(), c.tagged(), mode) {
                    return Self::native(z);
                }
                self.rare_fused(b.tag_bits(), c.tag_bits(), mode)
            }

            /// Same-encoding `div_round` with ties to even in constant expressions.
            pub const fn const_div(self, b: Self) -> Self {
                self.const_div_round(b, Rounding::HalfEven).0
            }
            /// Same-encoding `div_round` with explicit rounding and flags.
            pub const fn const_div_round(self, b: Self, mode: Rounding) -> (Self, Status) {
                layout!(same_divide $storage, Self, self, b, mode)
            }

            /// Same-encoding `rem_round` with ties to even in constant expressions.
            pub const fn const_rem(self, b: Self) -> Self {
                self.const_rem_round(b, Rounding::HalfEven).0
            }
            /// Same-encoding `rem_round` with explicit rounding and flags.
            pub const fn const_rem_round(self, b: Self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::remainder::<layout!($storage), _>(self.tagged(), b.tagged()) {
                    return Self::native(z);
                }
                Self::result(Self::FORMAT.const_remainder(self.fields(), b.fields(), $p, mode))
            }

            /// Adds with explicit rounding and flags.
            pub fn add_round<B: DecimalEncoding<Bits = $storage>>(
                self,
                b: B,
                r: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::sum::<layout!($storage), _>(self.tagged(), Self::tag(b), false, r) {
                    return Self::native(z);
                }
                self.rare_sum((b.to_bits(), B::DPD), false, r)
            }

            /// Subtracts with explicit rounding and flags.
            pub fn sub_round<B: DecimalEncoding<Bits = $storage>>(
                self,
                b: B,
                r: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::sum::<layout!($storage), _>(self.tagged(), Self::tag(b), true, r) {
                    return Self::native(z);
                }
                self.rare_sum((b.to_bits(), B::DPD), true, r)
            }

            /// Multiplies with explicit rounding and flags.
            pub fn mul_round<B: DecimalEncoding<Bits = $storage>>(
                self,
                b: B,
                r: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::product::<layout!($storage), _>(self.tagged(), Self::tag(b), r) {
                    return Self::native(z);
                }
                self.rare_product((b.to_bits(), B::DPD), r)
            }

            /// Divides with explicit rounding and flags.
            pub fn div_round(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                r: Rounding,
            ) -> (Self, Status) {
                layout!(divide $storage, Self, self, b, r)
            }

            /// Encode fields which have already been rounded once.
            #[inline]
            const fn result((x, flags): ($fields, Status)) -> (Self, Status) {
                (Self::encode(x), flags)
            }

            /// Round a bounded intermediate.
            #[inline]
            const fn round_value(v: crate::bounded::Value, mode: Rounding) -> ($fields, Status) {
                match finish::value::<layout!($storage), _>(&v, mode) {
                    Some((x, flags)) => ($fields::rounded(x), flags),
                    None => Self::rare_rounding(v, mode),
                }
            }

            /// Round an exact number of up to 128 bits.
            #[inline]
            const fn round_short(
                neg: bool,
                m: u128,
                e: i64,
                mode: Rounding,
            ) -> ($fields, Status) {
                match finish::compact::<layout!($storage), _>(neg, m, e, mode) {
                    Some((x, flags)) => ($fields::rounded(x), flags),
                    None => {
                        let m = crate::integer::extend(m);
                        Self::rare_rounding(crate::bounded::Value::new(neg, m, e), mode)
                    }
                }
            }

            /// Results next to the exponent limits. Keep this code and its
            /// stack frame out of the common path.
            #[cold]
            #[inline(never)]
            const fn rare_rounding(v: crate::bounded::Value, mode: Rounding) -> ($fields, Status) {
                let (x, flags) = finish::round_value::<layout!($storage), _>(v, mode);
                ($fields::rounded(x), flags)
            }

            /// Narrow a bounded intermediate directly to the target word.
            pub(crate) const fn reduction_round(
                v: crate::bounded::Value,
                mode: Rounding,
            ) -> (Self, Status) {
                Self::result(Self::round_value(v, mode))
            }

            /// Round a bounded result to nearest with ties to even.
            pub(crate) const fn rounded(v: crate::bounded::Value) -> Self {
                Self::reduction_round(v, Rounding::HalfEven).0
            }

            /// Convert a bounded operand with IEEE status in a constant expression.
            /// Preserve signaling state and keep low diagnostic digits.
            pub const fn const_from_with_status(
                x: crate::ConstOperand,
                mode: Rounding,
            ) -> (Self, Status) {
                if matches!(x.0.kind, Kind::Finite) {
                    return Self::reduction_round(x.0.wide(), mode);
                }
                let payload = x.diagnostic($p - 1);
                (Self::encode($fields::diagnostic(payload)), Status::EMPTY)
            }

            /// Check that a cross-format conversion is numerically exact.
            pub(crate) const fn exact(x: Decoded) -> Result<Self, ConversionError> {
                if matches!(x.kind, Kind::Finite) {
                    return Self::exact_finite(x.wide());
                }
                Self::exact_wide(Fields {
                    kind: x.kind,
                    ..Fields::finite(x.neg, x.coeff, 0)
                })
            }

            /// Preserve the full diagnostic across an exact conversion.
            pub(crate) const fn exact_wide(x: Fields) -> Result<Self, ConversionError> {
                if matches!(x.kind, Kind::Finite) {
                    return Self::exact_finite(x.wide());
                }
                if !crate::bounded::greater(crate::bounded::POWERS[$p - 1], x.wide().m) {
                    return Err(ConversionError::Inexact);
                }
                Ok(Self::encode($fields::diagnostic(x)))
            }

            /// Preserve the preferred quantum until the format requires a shift.
            pub(crate) const fn exact_finite(
                v: crate::bounded::Value,
            ) -> Result<Self, ConversionError> {
                Self::exact_result(Self::reduction_round(v, Rounding::HalfEven), false)
            }

            /// An exact subnormal is valid. Discarding only zeros affects
            /// the quantum, but leaves the numerical value unchanged.
            const fn exact_result(
                (value, flags): (Self, Status),
                quantum: bool,
            ) -> Result<Self, ConversionError> {
                if flags.contains(Status::OVERFLOW) {
                    Err(ConversionError::Range)
                } else if flags.contains(Status::INEXACT)
                    || quantum
                        && (flags.contains(Status::ROUNDED) || flags.contains(Status::CLAMPED))
                {
                    Err(ConversionError::Inexact)
                } else {
                    Ok(value)
                }
            }

            /// Parse with one rounding step and report all conditions.
            /// Special values retain their sign, signaling bit and payload.
            ///
            /// # Errors
            ///
            /// Rejects invalid syntax and oversized NaN payloads. An exponent of
            /// any length is valid and can overflow or underflow.
            pub fn parse_round(s: &str, mode: Rounding) -> Result<(Self, Status), ParseError> {
                Self::read(s, false, mode)
            }

            /// [`Self::parse_round`] in a constant expression.
            ///
            /// # Errors
            ///
            /// Rejects invalid syntax and oversized NaN payloads.
            pub const fn const_parse_round(
                s: &str,
                mode: Rounding,
            ) -> Result<(Self, Status), ParseError> {
                Self::const_read(s, false, mode)
            }

            /// Round text once. The exact parsers are strict and reject
            /// exponents outside every format.
            fn read(s: &str, strict: bool, mode: Rounding) -> Result<(Self, Status), ParseError> {
                match literal::short_runtime(s) {
                    Some(z) => Ok(Self::scanned(z, mode)),
                    None => Self::read_general(s, strict, mode),
                }
            }

            /// [`Self::read`] in a constant expression.
            const fn const_read(
                s: &str,
                strict: bool,
                mode: Rounding,
            ) -> Result<(Self, Status), ParseError> {
                match literal::short(s) {
                    Some(z) => Ok(Self::scanned(z, mode)),
                    None => Self::read_general(s, strict, mode),
                }
            }

            /// Round a short number.
            #[inline]
            const fn scanned((neg, m, e): (bool, u128, i64), mode: Rounding) -> (Self, Status) {
                Self::result(Self::round_short(neg, m, e, mode))
            }

            /// Round text that the short scanners decline.
            const fn read_general(
                s: &str,
                strict: bool,
                mode: Rounding,
            ) -> Result<(Self, Status), ParseError> {
                let Ok((kind, v)) = literal::general(s, strict) else {
                    return Err(ParseError);
                };
                if matches!(kind, Kind::Finite) {
                    return Ok(Self::reduction_round(v, mode));
                }
                if !crate::bounded::greater(crate::bounded::POWERS[$p - 1], v.m) {
                    return Err(ParseError);
                }
                let [a, b, c, d, ..] = v.m.into_limbs();
                let x = Fields {
                    kind,
                    neg: v.neg,
                    exp: 0,
                    coeff: Bits256::from_limbs([a, b, c, d]),
                };
                Ok((Self::encode($fields::diagnostic(x)), Status::EMPTY))
            }

            /// Parse without changing the value. The exponent may change
            /// to fit the format. Use [`Self::parse_quantum`] to forbid this.
            ///
            /// # Errors
            ///
            /// Rejects invalid input, overflow and any numerical rounding.
            pub fn parse_exact(s: &str) -> Result<Self, ConversionError> {
                Self::strict_result(Self::read(s, true, Rounding::HalfEven), false)
            }

            /// [`Self::parse_exact`] in a constant expression.
            ///
            /// # Errors
            ///
            /// Rejects invalid input, overflow and any numerical rounding.
            pub const fn const_parse_exact(s: &str) -> Result<Self, ConversionError> {
                Self::strict_result(Self::const_read(s, true, Rounding::HalfEven), false)
            }

            /// Parse without changing either the value or its exponent.
            /// This preserves signed zero and significant trailing zeros.
            ///
            /// # Errors
            ///
            /// Also rejects exact clamping and discarded trailing zeros.
            pub fn parse_quantum(s: &str) -> Result<Self, ConversionError> {
                Self::strict_result(Self::read(s, true, Rounding::HalfEven), true)
            }

            /// [`Self::parse_quantum`] in a constant expression.
            ///
            /// # Errors
            ///
            /// Also rejects exact clamping and discarded trailing zeros.
            pub const fn const_parse_quantum(s: &str) -> Result<Self, ConversionError> {
                Self::strict_result(Self::const_read(s, true, Rounding::HalfEven), true)
            }

            /// Reject text and any change that the strict parsers forbid.
            const fn strict_result(
                result: Result<(Self, Status), ParseError>,
                quantum: bool,
            ) -> Result<Self, ConversionError> {
                match result {
                    Ok(pair) => Self::exact_result(pair, quantum),
                    Err(ParseError) => Err(ConversionError::Invalid),
                }
            }

            /// Fused multiply-add with explicit rounding and flags.
            pub fn mul_add_round(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
                r: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::fused::<layout!($storage), _>(self.tagged(), Self::tag(b), Self::tag(d), r) {
                    return Self::native(z);
                }
                self.rare_fused(Self::raw(b), Self::raw(d), r)
            }

            /// Same-encoding comparison of two unrounded products in a constant expression.
            pub const fn const_cmp_products(self, b: Self, c: Self, d: Self) -> Option<Ordering> {
                let z = kernel::compare_products::<layout!($storage), _>([self.tagged(), b.tagged(), c.tagged(), d.tagged()]);
                if z.is_some() {
                    return z;
                }
                self.rare_compare_products([b.tag_bits(), c.tag_bits(), d.tag_bits()])
            }

            /// Compute `self * b + c * d` in a constant expression, ties to even.
            pub const fn const_mul_add_mul(self, b: Self, c: Self, d: Self) -> Self {
                self.const_mul_add_mul_round(b, c, d, Rounding::HalfEven).0
            }

            /// Same-encoding `mul_add_mul_round` for constant expressions.
            pub const fn const_mul_add_mul_round(
                self,
                b: Self,
                c: Self,
                d: Self,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::products::<layout!($storage), _>([self.tagged(), b.tagged(), c.tagged(), d.tagged()], false, mode) {
                    return Self::native(z);
                }
                self.rare_products([b.tag_bits(), c.tag_bits(), d.tag_bits()], false, mode)
            }

            /// Compute `self * b - c * d` in a constant expression, ties to even.
            pub const fn const_mul_sub_mul(self, b: Self, c: Self, d: Self) -> Self {
                self.const_mul_sub_mul_round(b, c, d, Rounding::HalfEven).0
            }

            /// Same-encoding `mul_sub_mul_round` for constant expressions.
            pub const fn const_mul_sub_mul_round(
                self,
                b: Self,
                c: Self,
                d: Self,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::products::<layout!($storage), _>([self.tagged(), b.tagged(), c.tagged(), d.tagged()], true, mode) {
                    return Self::native(z);
                }
                self.rare_products([b.tag_bits(), c.tag_bits(), d.tag_bits()], true, mode)
            }

            /// Compare two exact products. NaNs and zero times infinity are unordered.
            pub fn cmp_products(
                &self,
                b: &impl DecimalEncoding<Bits = $storage>,
                c: &impl DecimalEncoding<Bits = $storage>,
                d: &impl DecimalEncoding<Bits = $storage>,
            ) -> Option<Ordering> {
                let z = kernel::compare_products::<layout!($storage), _>([self.tagged(), Self::tag(*b), Self::tag(*c), Self::tag(*d)]);
                if z.is_some() {
                    return z;
                }
                self.rare_compare_products([Self::raw(*b), Self::raw(*c), Self::raw(*d)])
            }

            /// Compute `self * b + c * d`, rounding once to nearest, ties to even.
            pub fn mul_add_mul(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                c: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
            ) -> Self {
                self.mul_add_mul_round(b, c, d, Rounding::HalfEven).0
            }

            /// Compute `self * b + c * d`, returning only the final rounding conditions.
            pub fn mul_add_mul_round(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                c: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::products::<layout!($storage), _>([self.tagged(), Self::tag(b), Self::tag(c), Self::tag(d)], false, mode) {
                    return Self::native(z);
                }
                self.rare_products([Self::raw(b), Self::raw(c), Self::raw(d)], false, mode)
            }

            /// Compute `self * b - c * d`, rounding once to nearest, ties to even.
            pub fn mul_sub_mul(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                c: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
            ) -> Self {
                self.mul_sub_mul_round(b, c, d, Rounding::HalfEven).0
            }

            /// Compute `self * b - c * d`, returning only the final rounding conditions.
            pub fn mul_sub_mul_round(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                c: impl DecimalEncoding<Bits = $storage>,
                d: impl DecimalEncoding<Bits = $storage>,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::products::<layout!($storage), _>([self.tagged(), Self::tag(b), Self::tag(c), Self::tag(d)], true, mode) {
                    return Self::native(z);
                }
                self.rare_products([Self::raw(b), Self::raw(c), Self::raw(d)], true, mode)
            }

            /// Square root rounded to nearest, ties to even.
            #[inline]
            pub const fn sqrt(self) -> Self {
                self.sqrt_round(Rounding::HalfEven).0
            }

            /// Square root with the same signature as [`crate::DecimalRoots::try_sqrt`].
            ///
            /// # Errors
            ///
            /// Invalid operands produce an IEEE NaN inside `Ok`.
            #[inline]
            pub const fn try_sqrt(&self) -> Result<Self, crate::ConversionError> {
                Ok(self.sqrt())
            }

            /// Square root in the requested rounding direction, with conditions.
            #[inline]
            pub const fn sqrt_round(self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::sqrt::<layout!($storage), _>(self.tagged(), mode) {
                    return Self::native(z);
                }
                self.rare_sqrt(mode)
            }

            /// Truncating remainder, including invalid quotient diagnostics.
            pub fn rem_round(
                self,
                b: impl DecimalEncoding<Bits = $storage>,
                mode: Rounding,
            ) -> (Self, Status) {
                if let Some(z) = kernel::remainder::<layout!($storage), _>(self.tagged(), Self::tag(b)) {
                    return Self::native(z);
                }
                self.rare_remainder(Self::raw(b), mode)
            }

            /// Multiply by a power of ten and round once to the word format.
            pub const fn scaleb_round(self, power: i32, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::scaled::<layout!($storage), _>(self.tagged(), power as i64) {
                    return Self::native(z);
                }
                self.rare_scaleb(power, mode)
            }

            /// Round to the requested number of fractional places.
            pub const fn quantize_round(self, scale: i64, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::quantize::<layout!($storage), _>(self.tagged(), scale, mode) {
                    return Self::native(z);
                }
                self.rare_quantize(scale, mode)
            }

            /// Round to an integer, preserving positive exponents and infinities.
            pub const fn round_to_int(self, mode: Rounding) -> (Self, Status) {
                if let Some(z) = kernel::integral::<layout!($storage), _>(self.tagged(), mode) {
                    return Self::native(z);
                }
                let x = self.fields();
                if matches!(x.kind, Kind::Infinite) {
                    return (Self::encode(x), Status::EMPTY);
                }
                self.rare_quantize(0, mode)
            }

            /// Round a fast approximation without conditions.
            #[inline(never)]
            pub(crate) const fn quick_round(
                op: crate::elementary::approx::Op,
                mode: Rounding,
            ) -> Option<Self> {
                match Self::MATH.attempt(op, mode) {
                    Some(z) => Some(Self::math_result(z).0),
                    None => None,
                }
            }

            /// Same-encoding path for the concrete angle methods.
            pub(crate) const fn polar_round(self, x: Self, mode: Rounding) -> (Self, Status) {
                Self::math_result(Self::MATH.polar(
                    self.fields().math_word(),
                    x.fields().math_word(),
                    mode,
                ))
            }

            /// Polar angle of (x, self) in radians, preserving signed axes.
            /// An undecidable rounding signals [`Status::INSUFFICIENT_STORAGE`].
            pub fn atan2_round(
                self,
                x: impl DecimalEncoding<Bits = $storage>,
                mode: Rounding,
            ) -> (Self, Status) {
                Self::math_result(Self::MATH.polar(
                    self.fields().into(),
                    Self::operand(x).into(),
                    mode,
                ))
            }

            /// Adjacent number toward positive infinity.
            pub const fn next_up(self) -> Self {
                Self::encode(Self::FORMAT.next(self.fields(), false))
            }

            /// Adjacent number toward negative infinity.
            pub const fn next_down(self) -> Self {
                Self::encode(Self::FORMAT.next(self.fields(), true))
            }

            /// Adjacent number toward the target.
            pub const fn next_toward(self, target: Self) -> Self {
                Self::encode(Self::FORMAT.toward(self.fields(), target.fields()))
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
                Self::parse_round(s, Rounding::HalfEven).map(|(value, _)| value)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.fields().display(f, None)
            }
        }

        impl PartialEq for $name {
            fn eq(&self, b: &Self) -> bool {
                self.partial_cmp(b) == Some(Ordering::Equal)
            }
        }

        impl PartialOrd for $name {
            fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
                kernel::compare::<layout!($storage), _>(self.tagged(), b.tagged())
                    .or_else(|| self.rare_compare(*b))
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
                self.with_sign(!self.is_sign_negative())
            }
        }
    };
}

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

pair!(Bid32, Dpd32, u32, 8, 7, 96, DECIMAL32);
pair!(Bid64, Dpd64, u64, 10, 16, 384, DECIMAL64);
pair!(Bid96, Dpd96, Bits96, 12, 25, 1536, DECIMAL96);
pair!(Bid128, Dpd128, u128, 14, 34, 6144, DECIMAL128);

#[cfg(test)]
mod tests;

pair!(Bid256, Dpd256, Bits256, 22, 70, 1_572_864, DECIMAL256);
