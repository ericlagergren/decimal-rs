//! Precision, exponent bounds, exceptional values and final rounding.

use alloc::vec::Vec;
use core::{cmp::Ordering, fmt};

use crate::{Decimal, Kind, MAX_EXPONENT, MAX_PRECISION, Small, Status, midpoint::Rounding};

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
/// Use [`Self::eval`] or [`Self::eval_with`] for scoped expressions,
/// or [`Self::checked`] for a block with an automatic trap check.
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
    /// Maximum number of significant digits in a rounded result.
    pub(crate) p: usize,
    /// Minimum adjusted exponent of a normal result.
    pub(crate) emin: i64,
    /// Maximum adjusted exponent of a finite result.
    pub(crate) emax: i64,
    /// Apply decNumber limits to elementary functions.
    pub(crate) restricted: bool,
    /// Enforce the interchange bound on the stored exponent.
    pub(crate) clamp: bool,
    /// Reject rounding in basic arithmetic.
    pub(crate) exact: bool,
    /// Direction used for rounding.
    pub rounding: Rounding,
    /// Conditions reported by [`check`](Self::check).
    pub traps: Status,
    /// Accumulated conditions, independent of the trap mask.
    pub(crate) flags: Status,
}

impl Default for Context {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Context {
    /// Half-even rounding to 16 significant digits, wide exponent limits and no traps.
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

    /// The basic default context of the General Decimal Arithmetic
    /// specification. It keeps nine digits, rounds ties away from zero and
    /// traps every condition except [`Status::INEXACT`], [`Status::ROUNDED`],
    /// [`Status::SUBNORMAL`] and [`Status::LOST_DIGITS`].
    ///
    /// The extended default contexts have no traps. For decimal64, use
    /// `Context::DECIMAL64.with_traps(Status::EMPTY)`.
    ///
    /// ```
    /// use decimal::{Context, Decimal, Status};
    ///
    /// let mut ctx = Context::BASIC;
    /// let one = Decimal::ONE;
    /// let third = ctx.eval(|d| d(&one) / 3)?;
    /// assert_eq!(third.to_string(), "0.333333333");
    /// assert_eq!(ctx.eval(|d| d(&one) / 0), Err(Status::DIVISION_BY_ZERO));
    /// # Ok::<(), Status>(())
    /// ```
    pub const BASIC: Self = Self {
        p: 9,
        rounding: Rounding::HalfUp,
        traps: Status(
            Status::ALL.0
                & !(Status::ROUNDED.0
                    | Status::INEXACT.0
                    | Status::SUBNORMAL.0
                    | Status::LOST_DIGITS.0),
        ),
        ..Self::DEFAULT
    };

    /// decimal32 arithmetic, including exponent clamping.
    pub const DECIMAL32: Self = Self::ieee(7, 96);

    /// decimal64 arithmetic, including exponent clamping.
    pub const DECIMAL64: Self = Self::ieee(16, 384);

    /// decimal96 arithmetic, including exponent clamping.
    pub const DECIMAL96: Self = Self::ieee(25, 1536);

    /// decimal128 arithmetic, including exponent clamping.
    pub const DECIMAL128: Self = Self::ieee(34, 6144);
    /// Decimal256 arithmetic with exponent clamping.
    pub const DECIMAL256: Self = Self::ieee(70, 1_572_864);

    /// Exact basic arithmetic up to the precision ceiling. Nonterminating quotients are invalid.
    ///
    /// The length of a result follows the distance between the exponents of
    /// the operands, up to [`MAX_PRECISION`] digits. Use a finite precision
    /// for operands with untrusted exponents.
    pub const UNLIMITED: Self = Self {
        p: MAX_PRECISION,
        exact: true,
        ..Self::DEFAULT
    };

    /// Construct a clamped IEEE format with the corresponding normal exponent
    /// range.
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
    pub const fn new(precision: usize) -> Result<Self, InvalidContext> {
        if precision == 0 || precision > MAX_PRECISION {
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
    ///
    /// # Errors
    ///
    /// Returns [`InvalidContext`] for zero precision or more than 999,999,999
    /// digits.
    pub const fn new_gda(precision: usize) -> Result<Self, InvalidContext> {
        if precision == 0 || precision > 999_999_999 {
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
    pub const fn with_exponents(mut self, min: i64, max: i64) -> Result<Self, InvalidContext> {
        if min < -MAX_EXPONENT || min > 0 || max < 0 || max > MAX_EXPONENT {
            return Err(InvalidContext);
        }
        self.emin = min;
        self.emax = max;
        Ok(self)
    }

    /// Requests the restricted mathematical-function range used by decNumber.
    /// This also retains operand rounding flags on rejected
    /// [`crate::Simplified::Rescale`] calls. [`Self::new`] defaults to
    /// unrestricted mode and [`Self::new_gda`] to restricted mode.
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

    /// Highest stored exponent permitted by the current clamp setting.
    pub(crate) const fn etop(&self) -> i64 {
        if self.clamp {
            self.emax - self.p as i64 + 1
        } else {
            self.emax
        }
    }

    /// Merges conditions raised by a nested calculation or interchange conversion.
    pub const fn raise(&mut self, status: Status) {
        self.flags.0 |= status.0;
    }

    /// All conditions raised since the last reset.
    pub const fn status(&self) -> Status {
        self.flags
    }

    /// Returns and clears accumulated conditions.
    pub const fn clear_status(&mut self) -> Status {
        core::mem::replace(&mut self.flags, Status::EMPTY)
    }

    /// Reports accumulated trapped conditions.
    ///
    /// # Errors
    ///
    /// Returns the intersection of accumulated conditions and enabled traps
    /// when nonempty.
    pub const fn check(&self) -> Result<(), Status> {
        self.flags.check_traps(self.traps)
    }

    /// Whether a value is finite, nonzero and at least as large as the
    /// smallest normal number of this context.
    pub const fn is_normal(&self, x: &Decimal) -> bool {
        x.is_finite() && !x.is_zero() && x.adjusted() >= self.emin
    }

    /// Whether a nonzero finite value lies below the smallest normal number
    /// of this context.
    pub const fn is_subnormal(&self, x: &Decimal) -> bool {
        x.is_finite() && !x.is_zero() && x.adjusted() < self.emin
    }

    /// The radix of the arithmetic. This is `10`, or `1E+1` when the
    /// precision is a single digit.
    pub const fn radix(&self) -> Decimal {
        if self.p == 1 {
            Decimal::raw(false, Small(1), 1)
        } else {
            Decimal::raw(false, Small(10), 0)
        }
    }

    /// Returns the GDA class in this context.
    pub const fn class(&self, x: &Decimal) -> &'static str {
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
    ///
    /// # Errors
    ///
    /// A missing operand signals invalid operation and returns a quiet NaN in
    /// `Err`.
    pub const fn require_operand<'a>(
        &mut self,
        operand: Option<&'a Decimal>,
    ) -> Result<&'a Decimal, Decimal> {
        match operand {
            Some(x) => Ok(x),
            None => Err(self.invalid()),
        }
    }

    /// Signal an invalid operation and return a quiet NaN.
    pub(crate) const fn invalid(&mut self) -> Decimal {
        self.raise(Status::INVALID_OPERATION);
        Decimal::NAN
    }

    /// Report an exhausted work or precision budget.
    pub(crate) const fn limit(&mut self) -> Decimal {
        self.raise(Status::INSUFFICIENT_STORAGE);
        Decimal::NAN
    }

    /// Propagate the first signaling NaN, falling back to the first quiet
    /// NaN.
    #[inline]
    pub(crate) fn nan(&mut self, args: &[&Decimal]) -> Option<Decimal> {
        if args.iter().all(|x| x.is_finite()) {
            return None;
        }
        self.diagnostic(args)
    }

    /// Operands that are not all finite, which can still be infinities.
    #[cold]
    #[inline(never)]
    fn diagnostic(&mut self, args: &[&Decimal]) -> Option<Decimal> {
        // Signaling NaNs take priority over quiet NaNs. Within
        // each class propagate the leftmost diagnostic.
        let x = args
            .iter()
            .find(|x| x.is_signaling())
            .or_else(|| args.iter().find(|x| x.is_nan()))?;
        if x.is_signaling() {
            self.raise(Status::INVALID_OPERATION);
        }
        let mut y = (*x).clone();
        y.kind = Kind::Quiet;
        let max = self.p - usize::from(self.clamp);
        if y.precision() > max {
            y.coeff = y.coeff.low(max);
        }
        Some(y)
    }

    /// Largest finite magnitude with the requested sign.
    pub(crate) fn max_finite(&self, neg: bool) -> Decimal {
        Decimal::raw(
            neg,
            Small(1).scale(self.p).sub(&Small(1)),
            self.emax - self.p as i64 + 1,
        )
    }

    /// Signal overflow and select infinity or the largest finite magnitude.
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

    /// A sticky remainder is strictly less than one unit of the input coefficient.
    /// Callers supply at least one explicit guard digit when sticky is set.
    pub(crate) fn finish(&mut self, x: Decimal, sticky: bool) -> Decimal {
        self.finish_inner::<false>(x, sticky, &mut Vec::new())
    }

    /// Round an owned intermediate, returning demoted storage to the caller.
    pub(crate) fn finish_into(
        &mut self,
        x: Decimal,
        sticky: bool,
        spare: &mut Vec<u64>,
    ) -> Decimal {
        self.finish_inner::<true>(x, sticky, spare)
    }

    /// Returning operations compact their output even after a very large
    /// cut. Only a reusable destination retains the larger workspace.
    fn finish_inner<const REUSE: bool>(
        &mut self,
        mut x: Decimal,
        sticky: bool,
        spare: &mut Vec<u64>,
    ) -> Decimal {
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

        // Stored decimal limbs make the exact digit count constant time.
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
            let (mut q, inexact, half) = if REUSE {
                x.coeff.discard_owned(cut, sticky, digits, spare)
            } else {
                x.coeff.discard_known(cut, sticky, digits)
            };
            if inexact {
                self.flags |= Status::INEXACT;
                if tiny {
                    self.flags |= Status::UNDERFLOW;
                }
                if self.rounding.increment(x.neg, q.last(), half) {
                    q.increment();
                }
            }
            x.exp += cut;
            let kept = q.digits();
            adjusted = x.exp + kept as i64 - 1;
            // Rounding 99...9 up produces a power of ten.
            // Moving its last zero into the exponent is exact.
            if kept > self.p {
                q = if REUSE {
                    q.discard_owned(1, false, kept as i64, spare).0
                } else {
                    q.div_rem(&Small(10)).0
                };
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
    /// [`Status::CONVERSION_SYNTAX`] with [`Status::INVALID_OPERATION`].
    /// An exponent of any length is valid and can overflow or underflow.
    /// Use `s.parse::<Decimal>()` to parse exactly and handle a syntax
    /// error or an unsupported exponent as a `Result`.
    pub fn parse(&mut self, s: &str) -> Decimal {
        match Decimal::scan(s) {
            Ok(x) if x.is_nan() => {
                if x.coeff != Small(0) && x.precision() > self.p - usize::from(self.clamp) {
                    self.flags |= Status::CONVERSION_SYNTAX;
                    self.invalid()
                } else {
                    x
                }
            }
            Ok(x) => self.finish(x, false),
            Err(_) => {
                self.flags |= Status::CONVERSION_SYNTAX;
                self.invalid()
            }
        }
    }
}
