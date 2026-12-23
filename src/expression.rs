//! Scoped arithmetic with a single checked result.

use alloc::borrow::Cow;
use core::{cell::Cell, marker::PhantomData, ops};

use crate::{Context, Decimal, DecimalOperand, Status};

/// An operand of [`Context::eval`]. Operations run immediately in the
/// enclosing context. Borrowed inputs keep their original coefficients
/// until an operation needs to produce a result.
#[derive(Clone, Debug)]
#[must_use]
pub struct Expression<'scope> {
    /// The local context is copied out only while running one operation.
    context: &'scope Cell<Context>,
    /// An input or the owned result of a previous operation.
    value: Cow<'scope, Decimal>,
    /// Keep the lifetime invariant. Nested evaluations cannot exchange
    /// operands, even when the two contexts have the same precision.
    scope: PhantomData<fn(&'scope ()) -> &'scope ()>,
}

impl Context {
    /// Select which conditions turn an evaluation into an error.
    #[must_use]
    pub const fn with_traps(mut self, traps: Status) -> Self {
        self.traps = traps;
        self
    }

    /// Run a sequence of context operations and check its traps once.
    /// Changes to settings inside the closure stay local. The parent
    /// retains all uncleared conditions, even on error.
    ///
    /// # Errors
    ///
    /// Reports conditions from this block selected by the parent trap mask.
    pub fn checked<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> Result<T, Status> {
        let mut child = Self {
            flags: Status::EMPTY,
            ..*self
        };
        let value = f(&mut child);
        self.raise(child.flags);
        child.flags.check_traps(self.traps)?;
        Ok(value)
    }

    /// Evaluate an expression with this precision, rounding mode and trap mask.
    /// Each operator rounds at the point where it appears. Use
    /// [`Expression::mul_add`] for a fused operation. All conditions from
    /// this expression are merged into the caller's sticky flags.
    ///
    /// # Errors
    ///
    /// Returns all trapped conditions raised during this evaluation. Old
    /// flags alone never cause a new error. [`Context::new`] starts with
    /// an empty trap mask. Use [`Self::with_traps`] to select errors.
    ///
    /// ```
    /// use decimal::{Context, Decimal, Fixed64, Status};
    ///
    /// let mut cx = Context::new(50)?.with_traps(!(Status::INEXACT | Status::ROUNDED));
    /// let par = Decimal::from(100);
    /// let rate = Fixed64::<2>::from_raw(425);
    /// let days = 91;
    /// let price = cx.eval(|d| (d(&par) - d(&rate) * days / 360).quantize(6))?;
    /// assert_eq!(price.to_string(), "98.925694");
    /// assert_eq!(cx.eval(|d| d(&par) / 0), Err(Status::DIVISION_BY_ZERO));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn eval<'a>(
        &mut self,
        f: impl for<'s> FnOnce(&'s dyn Fn(&'a dyn DecimalOperand) -> Expression<'s>) -> Expression<'s>,
    ) -> Result<Decimal, Status> {
        let local = Cell::new(Self {
            flags: Status::EMPTY,
            ..*self
        });
        let bind = |x: &'a dyn DecimalOperand| Expression {
            context: &local,
            value: x.as_decimal(),
            scope: PhantomData,
        };
        let result = f(&bind);
        let cx = local.get();
        self.raise(cx.flags);
        cx.check()?;
        Ok(result.value.into_owned())
    }
}

impl Expression<'_> {
    /// Make the mutable borrow local to a single operation so two branches
    /// of an expression can independently use the same rounding policy.
    fn apply(mut self, f: impl FnOnce(&mut Context, &Decimal) -> Decimal) -> Self {
        let mut cx = self.context.get();
        self.value = Cow::Owned(f(&mut cx, &self.value));
        self.context.set(cx);
        self
    }

    /// Round to the requested number of fractional places.
    pub fn quantize(self, scale: i64) -> Self {
        self.apply(|cx, x| cx.quantize(x, scale))
    }

    /// Square this value without cloning its coefficient.
    pub fn square(&self) -> Self {
        let mut cx = self.context.get();
        let x = self.value.as_ref();
        let value = Cow::Owned(cx.mul(x, x));
        self.context.set(cx);
        Self {
            value,
            context: self.context,
            scope: PhantomData,
        }
    }

    /// Compute the principal square root with the context's square root rules.
    pub fn sqrt(self) -> Self {
        self.apply(|cx, x| cx.sqrt(x))
    }

    /// Compute `self * b + c` with one final rounding.
    pub fn mul_add(self, b: &Self, c: &Self) -> Self {
        self.apply(|cx, x| cx.fma(x, b.value.as_ref(), c.value.as_ref()))
    }
}

impl ops::Neg for Expression<'_> {
    type Output = Self;

    fn neg(self) -> Self {
        self.apply(Context::minus)
    }
}

/// Let the left operand supply the evaluation context for every operation.
macro_rules! binary {
    ($trait:ident, $op:ident) => {
        impl ops::$trait for Expression<'_> {
            type Output = Self;

            fn $op(self, rhs: Self) -> Self {
                self.$op(&rhs)
            }
        }

        impl<'s> ops::$trait<&Expression<'s>> for Expression<'s> {
            type Output = Self;

            fn $op(self, rhs: &Self) -> Self {
                self.$op(rhs.value.as_ref())
            }
        }

        impl<T: DecimalOperand> ops::$trait<&T> for Expression<'_> {
            type Output = Self;

            fn $op(self, rhs: &T) -> Self {
                self.apply(|cx, x| cx.$op(x, rhs))
            }
        }

        impl ops::$trait<i32> for Expression<'_> {
            type Output = Self;

            fn $op(self, rhs: i32) -> Self {
                self.$op(&Decimal::from(rhs))
            }
        }
    };
}

binary!(Add, add);
binary!(Sub, sub);
binary!(Mul, mul);
binary!(Div, div);
binary!(Rem, rem);
