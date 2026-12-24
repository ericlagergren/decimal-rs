//! Operators on values that borrow a context across statements.

use core::{fmt, ops, ptr};

use crate::{Context, Decimal, Status};

/// An error carried by a [`BoundDecimal`] until [`BoundDecimal::finish`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum EvalError {
    /// The operands borrow different contexts, even if their settings match.
    MixedContexts,
    /// Conditions selected by the trap mask at the failing operation.
    Trapped(Status),
}

impl fmt::Display for EvalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MixedContexts => f.write_str("operands belong to different contexts"),
            Self::Trapped(flags) => write!(f, "decimal trap {flags:?}"),
        }
    }
}

impl core::error::Error for EvalError {}

/// A decimal that uses the same [`Context`] for each operator.
///
/// Create operands with [`Context::bind`]. Each operation checks its traps.
/// An operator with a failed operand propagates the error without performing
/// arithmetic. Rust still evaluates both sides of a binary expression.
/// If both fail, the left error wins and [`Self::status`] includes both sets
/// of conditions. Use [`Self::finish`] to extract the result.
#[derive(Clone, Debug)]
#[must_use]
pub struct BoundDecimal<'cx> {
    /// All operands in one calculation must borrow this same instance.
    cx: &'cx Context,
    /// An exact input, a rounded result or an earlier failure.
    value: Result<Decimal, EvalError>,
    /// Conditions from all operations contributing to this value.
    flags: Status,
}

impl Context {
    /// Bind a value without rounding it. Operators borrow the settings and
    /// keep conditions on the result, leaving this context's status alone.
    /// For scoped arithmetic that updates this context, use [`Self::eval`].
    ///
    /// ```
    /// use decimal::{Context, Rounding, Status};
    ///
    /// let cx = Context::new(2)?.with_rounding(Rounding::HalfUp);
    /// let one = cx.bind(1);
    /// let eighth = &one / cx.bind(8);
    /// let result = eighth * cx.bind(2);
    /// assert!(result.status().contains(Status::INEXACT));
    /// assert_eq!(result.finish()?.to_string(), "0.26");
    /// assert_eq!(cx.status(), Status::EMPTY);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    pub fn bind(&self, value: impl Into<Decimal>) -> BoundDecimal<'_> {
        BoundDecimal {
            cx: self,
            value: Ok(value.into()),
            flags: Status::EMPTY,
        }
    }
}

impl BoundDecimal<'_> {
    /// All conditions raised in producing this value, including untrapped ones.
    pub const fn status(&self) -> Status {
        self.flags
    }

    /// Extract the decimal after the last operation.
    ///
    /// # Errors
    ///
    /// Returns the first trap or context mismatch propagated to this value.
    pub fn finish(self) -> Result<Decimal, EvalError> {
        self.value
    }

    /// Check only the conditions raised by this operation. A previous
    /// failure skips the operation, including any work on large coefficients.
    fn apply(&self, op: impl FnOnce(&mut Context, &Decimal) -> Result<Decimal, EvalError>) -> Self {
        let mut cx = Context {
            flags: Status::EMPTY,
            ..*self.cx
        };
        let value = match &self.value {
            Err(e) => Err(*e),
            Ok(x) => {
                op(&mut cx, x).and_then(|z| cx.check().map(|()| z).map_err(EvalError::Trapped))
            }
        };
        Self {
            cx: self.cx,
            value,
            flags: self.flags | cx.status(),
        }
    }

    /// Keep both branches' flags even when an operand already failed.
    fn binary(
        &self,
        rhs: &Self,
        op: impl FnOnce(&mut Context, &Decimal, &Decimal) -> Decimal,
    ) -> Self {
        let mut result = self.apply(|cx, x| {
            let y = rhs.value.as_ref().map_err(|e| *e)?;
            if !ptr::eq(self.cx, rhs.cx) {
                return Err(EvalError::MixedContexts);
            }
            Ok(op(cx, x, y))
        });
        result.flags |= rhs.flags;
        result
    }
}

impl<'cx> ops::Neg for &BoundDecimal<'cx> {
    type Output = BoundDecimal<'cx>;

    fn neg(self) -> Self::Output {
        self.apply(|cx, x| Ok(cx.minus(x)))
    }
}

impl ops::Neg for BoundDecimal<'_> {
    type Output = Self;

    fn neg(self) -> Self {
        -&self
    }
}

/// Forward the owned, borrowed and assignment forms to the same operation.
macro_rules! binary {
    ($trait:ident, $method:ident, $assign:ident, $assign_method:ident) => {
        impl<'cx> ops::$trait<&BoundDecimal<'cx>> for &BoundDecimal<'cx> {
            type Output = BoundDecimal<'cx>;

            fn $method(self, rhs: &BoundDecimal<'cx>) -> Self::Output {
                self.binary(rhs, Context::$method)
            }
        }

        impl<'cx> ops::$trait<BoundDecimal<'cx>> for &BoundDecimal<'cx> {
            type Output = BoundDecimal<'cx>;

            fn $method(self, rhs: BoundDecimal<'cx>) -> Self::Output {
                self.$method(&rhs)
            }
        }

        impl ops::$trait<&Self> for BoundDecimal<'_> {
            type Output = Self;

            fn $method(self, rhs: &Self) -> Self {
                (&self).$method(rhs)
            }
        }

        impl ops::$trait for BoundDecimal<'_> {
            type Output = Self;

            fn $method(self, rhs: Self) -> Self {
                (&self).$method(&rhs)
            }
        }

        impl ops::$assign<&Self> for BoundDecimal<'_> {
            fn $assign_method(&mut self, rhs: &Self) {
                *self = ops::$trait::$method(&*self, rhs);
            }
        }

        impl ops::$assign for BoundDecimal<'_> {
            fn $assign_method(&mut self, rhs: Self) {
                self.$assign_method(&rhs);
            }
        }
    };
}

binary!(Add, add, AddAssign, add_assign);
binary!(Sub, sub, SubAssign, sub_assign);
binary!(Mul, mul, MulAssign, mul_assign);
binary!(Div, div, DivAssign, div_assign);
binary!(Rem, rem, RemAssign, rem_assign);
