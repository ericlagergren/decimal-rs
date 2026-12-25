//! Allocation-free control of the native IEEE word operations.

use crate::{DecimalInterchange, Rounding, Status};

/// Rounding direction, deferred traps and sticky status for BID and DPD.
/// The operand type supplies precision and exponent bounds. Operations
/// return their ordinary IEEE result even when the trap mask matches.
/// Use [`Self::checked`] for an automatic trap check at the end of a block.
/// Use [`Self::record`] to include a result from a directed math operation.
///
/// The remaining operations of the General Decimal Arithmetic specification,
/// such as [`Self::max`], [`Self::shift`] and [`Self::next_toward`], follow
/// that document. [Support](https://github.com/ericlagergren/decimal-rs/blob/main/SUPPORT.md#general-decimal-arithmetic)
/// lists the few differences between the two standards.
///
/// ```
/// use decimal::{Bid64, InterchangeContext, Rounding, Status};
/// let mut cx = InterchangeContext::new(Rounding::Floor);
/// cx.traps = Status::DIVISION_BY_ZERO;
/// let x = cx.div(Bid64::ONE, Bid64::ZERO);
/// assert!(x.is_infinite());
/// assert_eq!(cx.check(), Err(Status::DIVISION_BY_ZERO));
/// ```
#[derive(Copy, Clone, Debug, Default)]
pub struct InterchangeContext {
    /// Direction for operations that round.
    pub rounding: Rounding,
    /// Conditions reported by [`Self::check`].
    pub traps: Status,
    /// Conditions accumulated since the last reset.
    flags: Status,
}

/// Forward each operation to its native stateless kernel.
macro_rules! operations {
    ($($(#[$doc:meta])* $name:ident ($($arg:ident : $ty:ty),*) => $method:ident;)*) => {$(
        $(#[$doc])*
        pub fn $name<T:DecimalInterchange>(&mut self, x:T, $($arg:$ty),*) -> T {
            self.record(x.$method($($arg,)* self.rounding))
        }
    )*};
}

impl InterchangeContext {
    /// Start with no flags or traps. The default mode is half-even.
    pub const fn new(rounding: Rounding) -> Self {
        Self {
            rounding,
            traps: Status::EMPTY,
            flags: Status::EMPTY,
        }
    }

    /// Merge conditions, including those from another calculation.
    pub const fn raise(&mut self, status: Status) {
        self.flags.0 |= status.0;
    }

    /// Record the flags of a stateless operation and return its value.
    pub fn record<T>(&mut self, (value, flags): (T, Status)) -> T {
        self.raise(flags);
        value
    }

    /// All accumulated conditions, independent of the trap mask.
    pub const fn status(&self) -> Status {
        self.flags
    }

    /// Return and clear the flags. Preserve the trap mask and rounding.
    pub const fn clear_status(&mut self) -> Status {
        core::mem::replace(&mut self.flags, Status::EMPTY)
    }

    /// Inspect accumulated trapped conditions without clearing flags.
    ///
    /// # Errors
    ///
    /// Returns the set of conditions that match the trap mask.
    pub const fn check(&self) -> Result<(), Status> {
        self.flags.check_traps(self.traps)
    }

    /// Start a child calculation with inherited settings and empty flags.
    /// On normal return, merge its remaining flags and return them separately.
    /// A repeated condition is observable even if the parent already raised it.
    /// Changes to the child's settings stay local.
    pub fn scope<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> (T, Status) {
        let mut child = Self {
            flags: Status::EMPTY,
            ..*self
        };
        let value = f(&mut child);
        self.raise(child.flags);
        (value, child.flags)
    }

    /// Run a group of operations with a fresh status and check its traps.
    /// Merge the block's flags into this context even on error.
    ///
    /// # Errors
    ///
    /// Reports new conditions selected by the parent trap mask.
    ///
    /// ```
    /// use decimal::{Bid64, InterchangeContext, Rounding, Status};
    /// let mut cx = InterchangeContext::new(Rounding::Floor);
    /// cx.traps = Status::DIVISION_BY_ZERO;
    /// let result = cx.checked(|c| c.record(Bid64::ZERO.ln_round(c.rounding)));
    /// assert_eq!(result, Err(Status::DIVISION_BY_ZERO));
    /// ```
    pub fn checked<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> Result<T, Status> {
        let (value, flags) = self.scope(f);
        flags.check_traps(self.traps)?;
        Ok(value)
    }

    operations! {
        /// Add two values.
        add(y:T) => add_round;
        /// Subtract the second value.
        sub(y:T) => sub_round;
        /// Multiply two values.
        mul(y:T) => mul_round;
        /// Divide by the second value.
        div(y:T) => div_round;
        /// Remainder using a truncating quotient.
        rem(y:T) => rem_round;
        /// Fused multiply-add with a single rounding.
        fma(y:T,z:T) => mul_add_round;
        /// Compute `x * y + z * w` with a single rounding.
        mul_add_mul(y:T,z:T,w:T) => mul_add_mul_round;
        /// Compute `x * y - z * w` with a single rounding.
        mul_sub_mul(y:T,z:T,w:T) => mul_sub_mul_round;
        /// Square root in the selected direction.
        sqrt() => sqrt_round;
        /// Scale by a power of ten.
        scaleb(power:i32) => scaleb_round;
        /// Round to the requested number of fractional digits.
        quantize(scale:i64) => quantize_round;
        /// Round to a whole number.
        round_to_int() => round_to_int;
    }
}

/// Verify the production state transitions for arbitrary masks, including
/// overlap between the parent, two nested children and the trap mask.
#[cfg(kani)]
#[kani::proof]
fn interchange_scope_flags() {
    let (a, b, c, t): (u16, u16, u16, u16) = kani::any();
    let mut env = InterchangeContext::new(Rounding::Floor);
    env.traps = Status(t);
    env.raise(Status(a));
    let (inner, outer) = env.scope(|cx| {
        cx.raise(Status(b));
        cx.traps = Status::EMPTY;
        cx.rounding = Rounding::Up;
        cx.scope(|nested| nested.record(((), Status(c)))).1
    });
    assert_eq!(inner.0, c);
    assert_eq!(outer.0, b | c);
    assert_eq!(env.traps.0, t);
    assert_eq!(env.rounding, Rounding::Floor);
    let expected = (a | b | c) & t;
    assert_eq!(env.check().is_ok(), expected == 0);
    assert_eq!(env.check().err().unwrap_or_default().0, expected);
    assert_eq!(env.clear_status().0, a | b | c);
    assert!(env.status().is_empty());
}
