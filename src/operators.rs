//! Shared forwarding implementations for floating-point arithmetic.
//! The borrowed operation is the primitive for Decimal. The interchange
//! types are Copy, so their primitive consumes two words.

use core::{
    iter::{Product, Sum},
    ops,
};

use crate::{Bid32, Bid64, Bid128, Dpd32, Dpd64, Dpd128};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal};

/// Supplies mixed ownership, assignments and the remaining ownership form.
macro_rules! op {
    // Division needs a finite precision for repeating quotients.
    (@context div) => { Context::DEFAULT };
    (@context $name:ident) => { Context::UNLIMITED };
    (Decimal, $trait:ident, $name:ident, $assign:ident, $method:ident) => {
        impl ops::$trait for &Decimal {
            type Output = Decimal;

            fn $name(self, rhs: Self) -> Decimal {
                let mut ctx = op!(@context $name);
                ctx.$name(self, rhs)
            }
        }

        impl ops::$trait for Decimal {
            type Output = Self;

            fn $name(self, rhs: Self) -> Self {
                ops::$trait::$name(&self, &rhs)
            }
        }

        op!(@forward Decimal, $trait, $name, $assign, $method);
    };
    ($ty:ident, $trait:ident, $name:ident, $assign:ident, $method:ident) => {
        impl ops::$trait for &$ty {
            type Output = $ty;

            fn $name(self, rhs: Self) -> $ty {
                ops::$trait::$name(*self, *rhs)
            }
        }

        op!(@forward $ty, $trait, $name, $assign, $method);
    };
    (@forward $ty:ident, $trait:ident, $name:ident, $assign:ident, $method:ident) => {
        impl ops::$trait<&$ty> for $ty {
            type Output = Self;

            fn $name(self, rhs: &Self) -> Self {
                ops::$trait::$name(&self, rhs)
            }
        }

        impl ops::$trait<$ty> for &$ty {
            type Output = $ty;

            fn $name(self, rhs: $ty) -> $ty {
                ops::$trait::$name(self, &rhs)
            }
        }

        impl ops::$assign<&$ty> for $ty {
            fn $method(&mut self, rhs: &Self) {
                *self = ops::$trait::$name(&*self, rhs)
            }
        }

        impl ops::$assign for $ty {
            fn $method(&mut self, rhs: Self) {
                self.$method(&rhs)
            }
        }
    };
}

/// Reduce left to right. Starting with the first operand preserves
/// its quantum and avoids rounding a single arbitrary-precision input.
macro_rules! arithmetic {
    ($ty:ident) => {
        op!($ty, Add, add, AddAssign, add_assign);
        op!($ty, Sub, sub, SubAssign, sub_assign);
        op!($ty, Mul, mul, MulAssign, mul_assign);
        op!($ty, Div, div, DivAssign, div_assign);
        op!($ty, Rem, rem, RemAssign, rem_assign);

        impl Sum for $ty {
            fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
                iter.reduce(ops::Add::add).unwrap_or(Self::ZERO)
            }
        }

        impl Product for $ty {
            fn product<I: Iterator<Item = Self>>(iter: I) -> Self {
                iter.reduce(ops::Mul::mul).unwrap_or(Self::ONE)
            }
        }

        impl<'a> Sum<&'a $ty> for $ty {
            fn sum<I: Iterator<Item = &'a $ty>>(mut iter: I) -> Self {
                match iter.next() {
                    Some(first) => iter.fold(first.clone(), ops::Add::add),
                    None => Self::ZERO,
                }
            }
        }

        impl<'a> Product<&'a $ty> for $ty {
            fn product<I: Iterator<Item = &'a $ty>>(mut iter: I) -> Self {
                match iter.next() {
                    Some(first) => iter.fold(first.clone(), ops::Mul::mul),
                    None => Self::ONE,
                }
            }
        }
    };
}

#[cfg(feature = "alloc")]
arithmetic!(Decimal);
arithmetic!(Bid32);
arithmetic!(Bid64);
arithmetic!(Bid128);
arithmetic!(Dpd32);
arithmetic!(Dpd64);
arithmetic!(Dpd128);
