//! Shared forwarding implementations for floating-point arithmetic.
//! Decimal assignments can consume the previous coefficient. The interchange
//! types are Copy, so their primitive consumes two words.

use core::{
    iter::{Product, Sum},
    ops,
};

use crate::{Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Rounding};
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

        op!(@forward Decimal, Decimal, $trait, $name, $assign, $method);
    };
    ($ty:ident, $rhs:ident, $trait:ident, $name:ident, $assign:ident, $method:ident, $round:ident) => {
        impl ops::$trait<$rhs> for $ty {
            type Output = Self;

            fn $name(self, rhs: $rhs) -> Self {
                self.$round(rhs, Rounding::HalfEven).0
            }
        }

        impl ops::$trait<&$rhs> for &$ty {
            type Output = $ty;

            fn $name(self, rhs: &$rhs) -> $ty {
                ops::$trait::$name(*self, *rhs)
            }
        }

        op!(@forward $ty, $rhs, $trait, $name, $assign, $method);
    };
    (@write Decimal, $trait:ident, $name:ident, $method:ident, $x:ident, $y:ident) => {
        crate::decimal::arithmetic::assign::$method($x, $y)
    };
    (@write $ty:ident, $trait:ident, $name:ident, $method:ident, $x:ident, $y:ident) => {
        *$x = ops::$trait::$name(&*$x, $y)
    };
    (@forward $ty:ident, $rhs:ident, $trait:ident, $name:ident, $assign:ident, $method:ident) => {
        impl ops::$trait<&$rhs> for $ty {
            type Output = Self;

            fn $name(self, rhs: &$rhs) -> Self {
                ops::$trait::$name(&self, rhs)
            }
        }

        impl ops::$trait<$rhs> for &$ty {
            type Output = $ty;

            fn $name(self, rhs: $rhs) -> $ty {
                ops::$trait::$name(self, &rhs)
            }
        }

        impl ops::$assign<&$rhs> for $ty {
            fn $method(&mut self, rhs: &$rhs) {
                op!(@write $ty, $trait, $name, $method, self, rhs)
            }
        }

        impl ops::$assign<$rhs> for $ty {
            fn $method(&mut self, rhs: $rhs) {
                self.$method(&rhs)
            }
        }
    };
}

/// Reduce left to right. Starting with the first operand preserves
/// its quantum and avoids rounding a single arbitrary-precision input.
macro_rules! arithmetic {
    ($ty:ident $(, $rhs:ident, $same_add:ident)?) => {
        arithmetic!(@ops $ty $(, $rhs, $same_add)?);

        impl Sum for $ty {
            fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
                arithmetic!(@sum $ty, iter)
            }
        }

        impl Product for $ty {
            fn product<I: Iterator<Item = Self>>(iter: I) -> Self {
                iter.reduce(ops::Mul::mul).unwrap_or(Self::ONE)
            }
        }

        impl<'a> Sum<&'a $ty> for $ty {
            fn sum<I: Iterator<Item = &'a $ty>>(iter: I) -> Self {
                arithmetic!(@sum_ref $ty, iter)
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
    (@sum Decimal, $iter:ident) => { crate::reduction::sum($iter) };
    (@sum_ref Decimal, $iter:ident) => { crate::reduction::sum($iter) };
    (@sum $ty:ident, $iter:ident) => { $iter.reduce(ops::Add::add).unwrap_or(Self::ZERO) };
    (@sum_ref $ty:ident, $iter:ident) => {
        $iter.copied().reduce(ops::Add::add).unwrap_or(Self::ZERO)
    };
    (@ops Decimal) => {
        op!(Decimal, Add, add, AddAssign, add_assign);
        op!(Decimal, Sub, sub, SubAssign, sub_assign);
        op!(Decimal, Mul, mul, MulAssign, mul_assign);
        op!(Decimal, Div, div, DivAssign, div_assign);
        op!(Decimal, Rem, rem, RemAssign, rem_assign);
    };
    (@ops $ty:ident, $other:ident, $same_add:ident) => {
        arithmetic!(@pair $ty, $ty, $same_add);
        arithmetic!(@pair $ty, $other, add_round);
    };
    (@pair $ty:ident, $rhs:ident, $add:ident) => {
        op!($ty, $rhs, Add, add, AddAssign, add_assign, $add);
        op!($ty, $rhs, Sub, sub, SubAssign, sub_assign, sub_round);
        op!($ty, $rhs, Mul, mul, MulAssign, mul_assign, mul_round);
        op!($ty, $rhs, Div, div, DivAssign, div_assign, div_round);
        op!($ty, $rhs, Rem, rem, RemAssign, rem_assign, rem_round);
    };
}

#[cfg(feature = "alloc")]
arithmetic!(Decimal);
arithmetic!(Bid32, Dpd32, add_impl);
arithmetic!(Bid64, Dpd64, add_impl);
arithmetic!(Bid96, Dpd96, add_impl);
arithmetic!(Bid128, Dpd128, add_impl);
arithmetic!(Bid256, Dpd256, add_impl);
arithmetic!(Dpd32, Bid32, add_round);
arithmetic!(Dpd64, Bid64, add_round);
arithmetic!(Dpd96, Bid96, add_round);
arithmetic!(Dpd128, Bid128, add_round);
arithmetic!(Dpd256, Bid256, add_round);
