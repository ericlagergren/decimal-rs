use crate::{coeff::ten, Decimal, Kind, Small, MAX_EXPONENT, MAX_PRECISION};
use core::{cmp::Ordering, fmt, ops};

pub use crate::midpoint::Rounding;
/// Accumulated arithmetic conditions. Combine masks with `|`.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Status(pub(crate) u16);
macro_rules! flags {
    ($($name:ident = $bit:literal => $doc:literal),*) => {
        impl Status {
            $(#[doc = $doc] pub const $name: Self = Self(1 << $bit);)*
        }

        impl fmt::Debug for Status {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let mut d = f.debug_set();
                $(if self.contains(Self::$name) { d.entry(&stringify!($name)); })*
                d.finish()
            }
        }
    };
}
flags!(
    CLAMPED = 0 => "An exponent was constrained to fit the representation.",
    CONVERSION_SYNTAX = 1 => "A literal was malformed.",
    DIVISION_BY_ZERO = 2 => "A nonzero finite value was divided by zero.",
    DIVISION_IMPOSSIBLE = 3 => "The integer quotient does not fit the context.",
    DIVISION_UNDEFINED = 4 => "Both dividend and divisor were zero.",
    INEXACT = 5 => "The result differs from the mathematical value.",
    INVALID_OPERATION = 6 => "An operand is outside an operation's domain.",
    OVERFLOW = 7 => "The rounded magnitude exceeds the finite range.",
    ROUNDED = 8 => "Digits were discarded, possibly only zeros.",
    SUBNORMAL = 9 => "The adjusted exponent before rounding was below Emin.",
    UNDERFLOW = 10 => "A tiny result was rounded inexactly.",
    INSUFFICIENT_STORAGE = 11 => "A calculation exceeded a configured resource bound.",
    INVALID_CONTEXT = 12 => "A restricted mathematical function rejected the context.",
    LOST_DIGITS = 13 => "Simplified arithmetic rounded an operand inexactly."
);
impl Status {
    /// No conditions.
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
/// A precision or exponent bound is out of range.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidContext;
impl fmt::Display for InvalidContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid decimal context")
    }
}
impl core::error::Error for InvalidContext {}

/// Arithmetic settings and sticky conditions. No thread-local state is used.
///
/// `check` reports trapped conditions without panicking. Flags persist until cleared.
#[derive(Clone, Copy, Debug)]
pub struct Context {
    pub(crate) p: usize,
    pub(crate) emin: i64,
    pub(crate) emax: i64,
    pub(crate) restricted: bool,
    pub(crate) clamp: bool,
    pub(crate) exact: bool,
    /// Direction used for rounding.
    pub rounding: Rounding,
    /// Conditions reported by [`check`](Self::check).
    pub traps: Status,
    pub(crate) flags: Status,
}
use Decimal as D;
use Status as S;
impl Default for Context {
    fn default() -> Self {
        Self::DEFAULT
    }
}
impl Context {
    /// Go's zero context, with 16 significant digits and wide exponent limits.
    pub const DEFAULT: Self = Self {
        p: 16,
        emin: -MAX_EXPONENT,
        emax: MAX_EXPONENT,
        restricted: false,
        clamp: false,
        exact: false,
        rounding: Rounding::HalfEven,
        traps: S::EMPTY,
        flags: S::EMPTY,
    };
    /// Decimal32 arithmetic, including exponent clamping.
    pub const DECIMAL32: Self = Self::ieee(7, 96);
    /// Decimal64 arithmetic, including exponent clamping.
    pub const DECIMAL64: Self = Self::ieee(16, 384);
    /// Decimal128 arithmetic, including exponent clamping.
    pub const DECIMAL128: Self = Self::ieee(34, 6144);
    /// Exact basic arithmetic up to the precision ceiling. Nonterminating quotients are invalid.
    pub const UNLIMITED: Self = Self {
        p: MAX_PRECISION,
        exact: true,
        ..Self::DEFAULT
    };
    const fn ieee(p: usize, emax: i64) -> Self {
        Self {
            p,
            emax,
            emin: 1 - emax,
            clamp: true,
            traps: S(S::ALL.0 & !(S::ROUNDED.0 | S::INEXACT.0 | S::SUBNORMAL.0)),
            ..Self::DEFAULT
        }
    }
    /// Creates a wide-exponent context with the given significant digit count.
    pub fn new(precision: usize) -> Result<Self, InvalidContext> {
        if !(1..=MAX_PRECISION).contains(&precision) {
            return Err(InvalidContext);
        }
        Ok(Self {
            p: precision,
            ..Self::DEFAULT
        })
    }
    /// Creates a context using decNumber math limits and its extended precision range.
    ///
    /// Only use trusted precision values. A context is cheap to construct, but
    /// operations such as division can allocate space for all requested digits.
    pub fn new_gda(precision: usize) -> Result<Self, InvalidContext> {
        if !(1..=999_999_999).contains(&precision) {
            return Err(InvalidContext);
        }
        Ok(Self {
            p: precision,
            restricted: true,
            ..Self::DEFAULT
        })
    }
    /// Sets minimum and maximum adjusted exponents, which must bracket zero.
    pub fn with_exponents(mut self, min: i64, max: i64) -> Result<Self, InvalidContext> {
        if !(-MAX_EXPONENT..=0).contains(&min) || !(0..=MAX_EXPONENT).contains(&max) {
            return Err(InvalidContext);
        }
        self.emin = min;
        self.emax = max;
        Ok(self)
    }
    /// Requests the restricted mathematical-function range used by decNumber.
    /// This is optional because the Go library permits wider exponents.
    pub const fn with_math_limits(mut self, restricted: bool) -> Self {
        self.restricted = restricted;
        self
    }
    /// Chooses a rounding mode.
    pub const fn with_rounding(mut self, r: Rounding) -> Self {
        self.rounding = r;
        self
    }
    /// Restricts encoded exponents to Emax − precision + 1.
    pub const fn with_clamp(mut self, clamp: bool) -> Self {
        self.clamp = clamp;
        self
    }
    /// Maximum significant digit count.
    pub const fn precision(&self) -> usize {
        self.p
    }
    /// Adjusted exponent bounds.
    pub const fn exponents(&self) -> (i64, i64) {
        (self.emin, self.emax)
    }
    /// Lowest representable exponent.
    pub const fn etiny(&self) -> i64 {
        self.emin - self.p as i64 + 1
    }
    pub(crate) fn etop(&self) -> i64 {
        if self.clamp {
            self.emax - self.p as i64 + 1
        } else {
            self.emax
        }
    }
    /// Merges conditions raised by a nested calculation or interchange conversion.
    pub fn raise(&mut self, status: Status) {
        self.flags |= status
    }
    /// All conditions raised since the last reset.
    pub const fn status(&self) -> Status {
        self.flags
    }
    /// Returns and clears accumulated conditions.
    pub fn clear_status(&mut self) -> Status {
        core::mem::take(&mut self.flags)
    }
    /// Reports accumulated trapped conditions.
    pub fn check(&self) -> Result<(), Status> {
        let flags = self.flags & self.traps;
        if flags.is_empty() {
            Ok(())
        } else {
            Err(flags)
        }
    }
    /// Returns the GDA class in this context.
    pub fn class(&self, x: &D) -> &'static str {
        match (x.kind, x.neg) {
            (Kind::Quiet, _) => "NaN",
            (Kind::Signaling, _) => "sNaN",
            (Kind::Infinite, true) => "-Infinity",
            (Kind::Infinite, false) => "+Infinity",
            (_, s) if x.is_zero() => {
                if s {
                    "-Zero"
                } else {
                    "+Zero"
                }
            }
            (_, s) if x.adjusted() < self.emin => {
                if s {
                    "-Subnormal"
                } else {
                    "+Subnormal"
                }
            }
            (_, true) => "-Normal",
            _ => "+Normal",
        }
    }
    /// Validates an optional operand at a nullable API boundary. A missing
    /// operand signals InvalidOperation and returns the quiet NaN result.
    pub fn require_operand<'a>(&mut self, operand: Option<&'a D>) -> Result<&'a D, D> {
        operand.ok_or_else(|| self.invalid())
    }
    pub(crate) fn invalid(&mut self) -> D {
        self.flags |= S::INVALID_OPERATION;
        D::NAN
    }
    pub(crate) fn limit(&mut self) -> D {
        self.flags |= S::INSUFFICIENT_STORAGE;
        D::NAN
    }
    pub(crate) fn nan(&mut self, args: &[&D]) -> Option<D> {
        let x = args
            .iter()
            .find(|x| x.is_signaling())
            .or_else(|| args.iter().find(|x| x.is_nan()))?;
        if x.is_signaling() {
            self.flags |= S::INVALID_OPERATION
        }
        let mut y = (*x).clone();
        y.kind = Kind::Quiet;
        let max = self.p - usize::from(self.clamp);
        if y.precision() > max {
            y.coeff = (y.coefficient() % ten(max)).into()
        }
        Some(y)
    }
    pub(crate) fn max_finite(&self, neg: bool) -> D {
        D::raw(
            neg,
            (ten(self.p) - 1u8).into(),
            self.emax - self.p as i64 + 1,
        )
    }
    pub(crate) fn overflow(&mut self, neg: bool) -> D {
        self.flags |= S::OVERFLOW | S::INEXACT | S::ROUNDED;
        if self.rounding.increment(neg, 9, Ordering::Greater) {
            D::INFINITY.with_sign(neg)
        } else {
            self.max_finite(neg)
        }
    }
    /// Rounds once, applying the context's exponent limits.
    pub fn round(&mut self, x: &D) -> D {
        self.finish(x.clone(), false)
    }
    // A sticky remainder is strictly less than one unit of the input coefficient.
    // Callers supply at least one explicit guard digit when sticky is set.
    pub(crate) fn finish(&mut self, mut x: D, sticky: bool) -> D {
        if !x.is_finite() {
            return self.nan(&[&x]).unwrap_or(x);
        }
        if x.is_zero() && !sticky {
            let e = x.exp.clamp(self.etiny(), self.etop());
            if e != x.exp {
                self.flags |= S::CLAMPED;
                x.exp = e
            }
            return x;
        }
        // ceil(log10(2) * 2^48) gives an upper bound. If every
        // possible digit count fits, avoid building a large power of ten.
        if !sticky && x.exp >= self.emin && x.exp <= self.etop() {
            if let crate::Coeff::Large(n) = &x.coeff {
                let upper = ((u128::from(n.bits()) * 84_732_411_018_728) >> 48) as i64 + 1;
                if upper <= self.p as i64 && x.exp + upper - 1 <= self.emax {
                    return x;
                }
            }
        }
        let digits = x.precision() as i64;
        let mut adjusted = x.exp + digits - 1;
        let tiny = adjusted < self.emin;
        if tiny {
            self.flags |= S::SUBNORMAL
        }
        let cut = (digits - self.p as i64).max(self.etiny() - x.exp).max(0);
        if cut > 0 || sticky {
            if self.exact {
                return self.limit();
            }
            self.flags |= S::ROUNDED;
            let (mut q, inexact, half) = x.coeff.discard_known(cut, sticky, digits);
            if inexact {
                self.flags |= S::INEXACT;
                if tiny {
                    self.flags |= S::UNDERFLOW
                }
                if self.rounding.increment(x.neg, q.last(), half) {
                    q = q.add(&Small(1))
                }
            }
            x.exp += cut;
            let kept = q.digits();
            adjusted = x.exp + kept as i64 - 1;
            if kept > self.p {
                q = q.div_rem(&Small(10)).0;
                x.exp += 1
            }
            x.coeff = q;
            if x.is_zero() {
                self.flags |= S::CLAMPED;
                return x;
            }
        }
        if adjusted > self.emax {
            return self.overflow(x.neg);
        }
        if x.exp > self.etop() {
            x.coeff = x.coeff.scale((x.exp - self.etop()) as usize);
            x.exp = self.etop();
            self.flags |= S::CLAMPED
        }
        x
    }
    /// Converts text and applies the context. Syntax errors raise a flag and return NaN.
    pub fn parse(&mut self, s: &str) -> D {
        match s.parse::<D>() {
            Ok(x) if x.is_nan() => {
                if x.coeff != Small(0) && x.precision() > self.p - usize::from(self.clamp) {
                    self.flags |= S::CONVERSION_SYNTAX;
                    D::NAN
                } else {
                    x
                }
            }
            Ok(x) => self.finish(x, false),
            Err(_) => {
                self.flags |= S::CONVERSION_SYNTAX;
                D::NAN
            }
        }
    }
}
