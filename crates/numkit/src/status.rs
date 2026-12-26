//! Conditions raised by decimal operations and collected by contexts.
//!
//! Combine conditions as a bit set. A context retains them until cleared.
//! Its trap mask selects which conditions to report when the caller checks
//! the result, independently of which conditions were recorded.

use core::{fmt, ops};

#[cfg(verus_keep_ghost)]
use vstd::prelude::verus_spec;

/// A set of conditions raised during decimal arithmetic.
///
/// Combine conditions with `|`. [`Self::contains`] tests whether
/// all requested conditions are set. [`Self::intersects`] tests
/// whether at least one is set.
///
/// ```
/// # #[cfg(feature = "alloc")] {
/// use numkit::{Context, Decimal, Status};
///
/// let mut ctx = Context::new(2)?;
/// let x = Decimal::new(120, 2);
/// assert_eq!(ctx.round(&x).to_string(), "1.2");
///
/// // Only a trailing zero was discarded.
/// assert_eq!(ctx.status(), Status::ROUNDED);
/// assert!(!ctx.status().contains(Status::INEXACT));
/// # }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
// Only the standalone verifier needs to unfold public masks through
// the field. Keep raw construction private to the library in all builds.
#[derive(Copy, Clone, Default, Eq, PartialEq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub struct Status(
    #[cfg(not(verus_keep_ghost))] pub(crate) u16,
    #[cfg(verus_keep_ghost)] pub u16,
);

/// Define condition masks and their diagnostic names together.
macro_rules! flags {
    ($($(#[$doc:meta])+ $name:ident = $bit:literal;)*) => {
        impl Status {
            $(
                $(#[$doc])+
                #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
                pub const $name: Self = Self(1 << $bit);
            )*
        }

        impl fmt::Debug for Status {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let mut d = f.debug_set();
                $(
                    if self.contains(Self::$name) {
                        d.entry(&stringify!($name));
                    }
                )*
                d.finish()
            }
        }
    };
}

flags! {
    /// An exponent was constrained to fit the representation.
    CLAMPED = 0;

    /// A literal was malformed. Also raises [`Self::INVALID_OPERATION`].
    CONVERSION_SYNTAX = 1;

    /// A nonzero finite value was divided by zero.
    DIVISION_BY_ZERO = 2;

    /// The integer quotient does not fit the context. Also raises
    /// [`Self::INVALID_OPERATION`].
    DIVISION_IMPOSSIBLE = 3;

    /// Both dividend and divisor were zero. Also raises
    /// [`Self::INVALID_OPERATION`].
    DIVISION_UNDEFINED = 4;

    /// The result differs from the mathematical value.
    INEXACT = 5;

    /// An operand is outside an operation's domain.
    INVALID_OPERATION = 6;

    /// The rounded magnitude exceeds the finite range.
    OVERFLOW = 7;

    /// Digits were discarded, possibly only zeros.
    ROUNDED = 8;

    /// The adjusted exponent before rounding was below Emin.
    SUBNORMAL = 9;

    /// A tiny result was rounded inexactly.
    UNDERFLOW = 10;

    /// A calculation exceeded a configured resource bound.
    INSUFFICIENT_STORAGE = 11;

    /// GDA invalid context condition, paired with [`Self::INVALID_OPERATION`].
    /// The context builders report invalid settings directly as errors.
    INVALID_CONTEXT = 12;

    /// Simplified arithmetic rounded an operand inexactly.
    LOST_DIGITS = 13;
}

impl Status {
    /// Check just the conditions selected by a deferred trap mask.
    #[cfg(not(verus_keep_ghost))]
    pub(crate) const fn check_traps(self, traps: Self) -> Result<(), Self> {
        let flags = Self(self.0 & traps.0);
        if flags.is_empty() { Ok(()) } else { Err(flags) }
    }

    /// No conditions.
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
    pub const EMPTY: Self = Self(0);

    /// Every defined condition.
    pub const ALL: Self = Self(16383);

    /// Whether all bits in the mask are present.
    pub const fn contains(self, mask: Self) -> bool {
        self.0 & mask.0 == mask.0
    }

    /// Whether any bit in the mask is present.
    pub const fn intersects(self, mask: Self) -> bool {
        self.0 & mask.0 != 0
    }

    /// Whether there are no conditions.
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }
}

impl ops::BitOr for Status {
    type Output = Self;

    fn bitor(self, b: Self) -> Self {
        Self(self.0 | b.0)
    }
}

impl ops::BitAnd for Status {
    type Output = Self;

    fn bitand(self, b: Self) -> Self {
        Self(self.0 & b.0)
    }
}

impl ops::BitOrAssign for Status {
    fn bitor_assign(&mut self, b: Self) {
        self.0 |= b.0
    }
}

impl ops::BitAndAssign for Status {
    fn bitand_assign(&mut self, b: Self) {
        self.0 &= b.0
    }
}

impl ops::BitXor for Status {
    type Output = Self;

    fn bitxor(self, b: Self) -> Self {
        Self(self.0 ^ b.0)
    }
}

impl ops::BitXorAssign for Status {
    fn bitxor_assign(&mut self, b: Self) {
        self.0 ^= b.0
    }
}

impl ops::Not for Status {
    type Output = Self;

    fn not(self) -> Self {
        Self(!self.0 & Self::ALL.0)
    }
}

impl fmt::Display for Status {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

impl core::error::Error for Status {}
