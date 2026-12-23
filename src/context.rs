//! Precision, exponent bounds, exceptional values and final rounding.

use core::{cmp::Ordering, fmt};

use crate::{
    Decimal, Kind, MAX_EXPONENT, MAX_PRECISION, Small, Status, coeff::ten, midpoint::Rounding,
};

/// A precision or exponent bound is out of range.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct InvalidContext;

impl fmt::Display for InvalidContext {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid decimal context")
    }
}

impl core::error::Error for InvalidContext {}

/// Precision, exponent limits, rounding mode and sticky conditions.
///
/// Arithmetic accumulates conditions in [`Self::status`]. A trap
/// selects which of these conditions [`Self::check`] reports. It
/// does not cause an immediate panic. Copying a context also
/// copies its current conditions.
///
/// # Examples
///
/// ```
/// use decimal::{Context, Decimal, Status};
///
/// let mut ctx = Context::new(4)?;
/// ctx.traps = Status::INEXACT;
/// let x = ctx.div(&Decimal::ONE, &Decimal::from(3));
///
/// assert_eq!(x.to_string(), "0.3333");
/// assert_eq!(ctx.check(), Err(Status::INEXACT));
/// assert_eq!(ctx.clear_status(), Status::ROUNDED | Status::INEXACT);
/// assert_eq!(ctx.check(), Ok(()));
/// # Ok::<(), decimal::InvalidContext>(())
/// ```
#[derive(Copy, Clone, Debug)]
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
        traps: Status::EMPTY,
        flags: Status::EMPTY,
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
            traps: Status(
                Status::ALL.0 & !(Status::ROUNDED.0 | Status::INEXACT.0 | Status::SUBNORMAL.0),
            ),
            ..Self::DEFAULT
        }
    }

    /// Creates a context with `precision` significant digits and
    /// rounding to nearest, ties to even.
    ///
    /// # Errors
    ///
    /// Returns [`InvalidContext`] if `precision` is zero or exceeds
    /// [`MAX_PRECISION`].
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

    /// Sets bounds on the adjusted exponent of a normal number.
    ///
    /// Subnormal numbers can extend down to [`Self::etiny`].
    ///
    /// # Errors
    ///
    /// Returns [`InvalidContext`] unless `min <= 0 <= max` and both
    /// magnitudes are at most [`MAX_EXPONENT`].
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

    /// Restricts the exponent to `Emax - precision + 1`.
    ///
    /// For example, at precision 3 with Emax 9, clamping converts
    /// `1E+9` to `1.00E+9`. This preserves the value and raises
    /// [`Status::CLAMPED`].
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
        self.flags |= status;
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
        if flags.is_empty() { Ok(()) } else { Err(flags) }
    }

    /// Returns the GDA class in this context.
    pub fn class(&self, x: &Decimal) -> &'static str {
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
    pub fn require_operand<'a>(
        &mut self,
        operand: Option<&'a Decimal>,
    ) -> Result<&'a Decimal, Decimal> {
        operand.ok_or_else(|| self.invalid())
    }

    pub(crate) fn invalid(&mut self) -> Decimal {
        self.flags |= Status::INVALID_OPERATION;
        Decimal::NAN
    }

    pub(crate) fn limit(&mut self) -> Decimal {
        self.flags |= Status::INSUFFICIENT_STORAGE;
        Decimal::NAN
    }

    pub(crate) fn nan(&mut self, args: &[&Decimal]) -> Option<Decimal> {
        // Signaling NaNs take priority over quiet NaNs. Within
        // each class propagate the leftmost diagnostic.
        let x = args
            .iter()
            .find(|x| x.is_signaling())
            .or_else(|| args.iter().find(|x| x.is_nan()))?;
        if x.is_signaling() {
            self.flags |= Status::INVALID_OPERATION;
        }
        let mut y = (*x).clone();
        y.kind = Kind::Quiet;
        let max = self.p - usize::from(self.clamp);
        if y.precision() > max {
            y.coeff = (y.coefficient() % ten(max)).into();
        }
        Some(y)
    }

    pub(crate) fn max_finite(&self, neg: bool) -> Decimal {
        Decimal::raw(
            neg,
            (ten(self.p) - 1u8).into(),
            self.emax - self.p as i64 + 1,
        )
    }

    pub(crate) fn overflow(&mut self, neg: bool) -> Decimal {
        self.flags |= Status::OVERFLOW | Status::INEXACT | Status::ROUNDED;
        if self.rounding.increment(neg, 9, Ordering::Greater) {
            Decimal::INFINITY.with_sign(neg)
        } else {
            self.max_finite(neg)
        }
    }

    /// Rounds once, applying the context's exponent limits.
    pub fn round(&mut self, x: &Decimal) -> Decimal {
        self.finish(x.clone(), false)
    }

    // A sticky remainder is strictly less than one unit of the input coefficient.
    // Callers supply at least one explicit guard digit when sticky is set.
    pub(crate) fn finish(&mut self, mut x: Decimal, sticky: bool) -> Decimal {
        if !x.is_finite() {
            return self.nan(&[&x]).unwrap_or(x);
        }
        if x.is_zero() && !sticky {
            let e = x.exp.clamp(self.etiny(), self.etop());
            if e != x.exp {
                self.flags |= Status::CLAMPED;
                x.exp = e;
            }
            return x;
        }

        // ceil(log10(2) * 2^48) gives an upper bound. If every
        // possible digit count fits, avoid building a large power of ten.
        if !sticky
            && x.exp >= self.emin
            && x.exp <= self.etop()
            && let crate::Coeff::Large(n) = &x.coeff
        {
            let upper = ((u128::from(n.bits()) * 84_732_411_018_728) >> 48) as i64 + 1;
            if upper <= self.p as i64 && x.exp + upper - 1 <= self.emax {
                return x;
            }
        }
        let digits = x.precision() as i64;
        let mut adjusted = x.exp + digits - 1;
        // Detect tininess before rounding. A subnormal can
        // round up to the smallest normal number.
        let tiny = adjusted < self.emin;
        if tiny {
            self.flags |= Status::SUBNORMAL;
        }
        // Both precision and Etiny can force digits out.
        // Taking the larger cut avoids rounding twice when
        // the first cut would have produced an exact tie.
        let cut = (digits - self.p as i64).max(self.etiny() - x.exp).max(0);
        if cut > 0 || sticky {
            if self.exact {
                return self.limit();
            }
            self.flags |= Status::ROUNDED;
            let (mut q, inexact, half) = x.coeff.discard_known(cut, sticky, digits);
            if inexact {
                self.flags |= Status::INEXACT;
                if tiny {
                    self.flags |= Status::UNDERFLOW;
                }
                if self.rounding.increment(x.neg, q.last(), half) {
                    q = q.add(&Small(1));
                }
            }
            x.exp += cut;
            let kept = q.digits();
            adjusted = x.exp + kept as i64 - 1;
            // Rounding 99...9 up produces a power of ten.
            // Moving its last zero into the exponent is exact.
            if kept > self.p {
                q = q.div_rem(&Small(10)).0;
                x.exp += 1;
            }
            x.coeff = q;
            if x.is_zero() {
                self.flags |= Status::CLAMPED;
                return x;
            }
        }
        if adjusted > self.emax {
            return self.overflow(x.neg);
        }
        if x.exp > self.etop() {
            x.coeff = x.coeff.scale((x.exp - self.etop()) as usize);
            x.exp = self.etop();
            self.flags |= Status::CLAMPED;
        }
        x
    }

    /// Parses a literal and rounds it in this context.
    ///
    /// An invalid literal returns a quiet NaN and raises
    /// [`Status::CONVERSION_SYNTAX`]. Use `s.parse::<Decimal>()`
    /// to parse exactly and handle a syntax error as a `Result`.
    pub fn parse(&mut self, s: &str) -> Decimal {
        match s.parse::<Decimal>() {
            Ok(x) if x.is_nan() => {
                if x.coeff != Small(0) && x.precision() > self.p - usize::from(self.clamp) {
                    self.flags |= Status::CONVERSION_SYNTAX;
                    Decimal::NAN
                } else {
                    x
                }
            }
            Ok(x) => self.finish(x, false),
            Err(_) => {
                self.flags |= Status::CONVERSION_SYNTAX;
                Decimal::NAN
            }
        }
    }
}
