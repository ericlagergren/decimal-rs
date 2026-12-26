//! BID and DPD words share arithmetic on decoded decimal fields.
//!
//! The word type selects the codec. Decode each operand in its own encoding,
//! apply the common arithmetic and finish in the left operand's format. Raw
//! word access must preserve redundant bits. Canonicalization and arithmetic
//! may choose a different encoding of the same number.

use core::{cmp::Ordering, fmt, ops, str::FromStr};

pub(crate) use self::encoding::Decoded;
#[cfg(feature = "alloc")]
use crate::{Context, Decimal};
use crate::{
    ConversionError, DecimalEncoding, DecimalOperand, Kind, ParseError, Rounding, Status,
    limbs::Term, literal,
};

mod wide;
pub use wide::Bits256;
pub(crate) use wide::Fields;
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
        layout!(reciprocal_divide $t, $a, $t::operand($b), $t::raw($b), $r)
    };
    (divide $storage:ident, $t:ident, $a:expr, $b:expr, $r:expr) => {{
        if let Some(z) = kernel::quotient::<layout!($storage), _>($a.tagged(), $t::tag($b), $r) {
            return $t::native(z);
        }
        $a.edge_quotient($t::raw($b), $r)
    }};
    // The reciprocal path wins for both short and full coefficients on
    // x86-64. On AArch64 the generic kernel wins for short coefficients.
    (same_divide u128, $t:ident, $a:expr, $b:expr, $r:expr) => {{
        if cfg!(target_arch = "x86_64") {
            layout!(reciprocal_divide $t, $a, $b.fields(), $b.tag_bits(), $r)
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
            $a.edge_quotient($b.tag_bits(), $r)
        }
    }};
    (reciprocal_divide $t:ident, $a:expr, $b:expr, $raw:expr, $r:expr) => {{
        // Each target has its faster seed.
        let narrow = cfg!(target_arch = "aarch64");
        let powers = &crate::bounded::compact::POW10;
        // Decoding is a large part of the time of a special case. Test for an
        // infinity or a NaN first, and for a zero divisor before decoding $a.
        if $a.is_finite()
            && $t::from_bits($raw.0).is_finite()
            && let b = $b
            && b.coeff != 0
            && let Some(z) = divide::quotient($a.fields(), b, $r, narrow, powers)
        {
            $t::result(z)
        } else {
            $a.edge_quotient($raw, $r)
        }
    }};
    // Limbs of a word to and from the carrier of its decoded fields.
    (unpack Bits256, $x:expr) => { Fields::unpack($x) };
    (unpack $storage:ident, $x:expr) => { Decoded::unpack::<layout!($storage), _>($x) };
    (pack Bits256, $x:expr, $dpd:expr) => { Fields::pack($x, $dpd) };
    (pack $storage:ident, $x:expr, $dpd:expr) => {
        Decoded::pack::<layout!($storage), _>($x, $dpd)
    };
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

#[macro_use]
mod define;
mod codec;
pub(crate) mod context;
mod divide;
mod encoding;
mod fast;
mod finish;
mod gda;
mod kernel;
#[cfg(feature = "alloc")]
pub(crate) use kernel::{double, quad};
mod narrow;
pub(crate) use narrow::split_group;
mod neighbor;
#[macro_use]
mod numeric;
mod reciprocal;
mod reductions;
pub use reductions::{Accumulate, BorrowedDot, BorrowedSum, ExactDot, ExactSum};
mod rounding;
mod transcendental;
use transcendental::Math;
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

pair!(Bid32, Dpd32, u32, 7, 96, DECIMAL32);
pair!(Bid64, Dpd64, u64, 16, 384, DECIMAL64);
pair!(Bid96, Dpd96, Bits96, 25, 1536, DECIMAL96);
pair!(Bid128, Dpd128, u128, 34, 6144, DECIMAL128);

#[cfg(test)]
mod reference;
#[cfg(test)]
mod tests;

pair!(Bid256, Dpd256, Bits256, 70, 1_572_864, DECIMAL256);
