//! One definition per operator, forwarded to every ownership form.
//!
//! Types whose arithmetic can fail panic at the operator, as the primitive
//! integers do. Their checked methods return the same failures as errors.
//! A sum or product starts from its first term, so the identity is needed
//! only for an empty iterator and need not be representable otherwise.

use crate::{Bid32, ConversionError, DecimalConvert};

/// Unwrap an operator's result, or panic at the caller of the operator.
#[inline]
#[track_caller]
pub(crate) fn check<T>(x: Result<T, ConversionError>) -> T {
    match x {
        Ok(x) => x,
        Err(e) => fail(e),
    }
}

/// Keep the panic out of the arithmetic path.
#[expect(clippy::panic, reason = "operators have no error channel")]
#[track_caller]
#[cold]
fn fail(e: ConversionError) -> ! {
    match e {
        ConversionError::DivisionByZero => panic!("attempt to divide by zero"),
        ConversionError::Range => panic!("arithmetic overflow"),
        e => panic!("arithmetic failed: {e}"),
    }
}

/// The value of an empty sum.
#[track_caller]
pub(crate) fn zero<T: DecimalConvert>() -> T {
    check(T::try_from_exact(&Bid32::ZERO))
}

/// The value of an empty product.
#[track_caller]
pub(crate) fn one<T: DecimalConvert>() -> T {
    check(T::try_from_exact(&Bid32::ONE))
}

/// Define binary operators from bodies over two references.
macro_rules! operators {
    (@+ $($t:tt)+) => { $crate::operators::operators!(@impl Add add AddAssign add_assign $($t)+); };
    (@- $($t:tt)+) => { $crate::operators::operators!(@impl Sub sub SubAssign sub_assign $($t)+); };
    (@* $($t:tt)+) => { $crate::operators::operators!(@impl Mul mul MulAssign mul_assign $($t)+); };
    (@/ $($t:tt)+) => { $crate::operators::operators!(@impl Div div DivAssign div_assign $($t)+); };
    (@% $($t:tt)+) => { $crate::operators::operators!(@impl Rem rem RemAssign rem_assign $($t)+); };
    (@& $($t:tt)+) => { $crate::operators::operators!(@impl BitAnd bitand BitAndAssign bitand_assign $($t)+); };
    (@| $($t:tt)+) => { $crate::operators::operators!(@impl BitOr bitor BitOrAssign bitor_assign $($t)+); };
    (@^ $($t:tt)+) => { $crate::operators::operators!(@impl BitXor bitxor BitXorAssign bitxor_assign $($t)+); };
    (
        @impl $trait:ident $name:ident $assign:ident $method:ident
        [$($g:tt)*] $ty:ty, [$($w:tt)*], |$a:ident, $b:ident| $body:expr
    ) => {
        impl<$($g)*> core::ops::$trait for &$ty $($w)* {
            type Output = $ty;

            #[inline]
            #[track_caller]
            fn $name(self, rhs: Self) -> $ty {
                let ($a, $b) = (self, rhs);
                $body
            }
        }

        impl<$($g)*> core::ops::$trait for $ty $($w)* {
            type Output = Self;

            #[inline]
            #[track_caller]
            fn $name(self, rhs: Self) -> Self {
                core::ops::$trait::$name(&self, &rhs)
            }
        }

        impl<$($g)*> core::ops::$trait<&Self> for $ty $($w)* {
            type Output = Self;

            #[inline]
            #[track_caller]
            fn $name(self, rhs: &Self) -> Self {
                core::ops::$trait::$name(&self, rhs)
            }
        }

        impl<$($g)*> core::ops::$trait<$ty> for &$ty $($w)* {
            type Output = $ty;

            #[inline]
            #[track_caller]
            fn $name(self, rhs: $ty) -> $ty {
                core::ops::$trait::$name(self, &rhs)
            }
        }

        impl<$($g)*> core::ops::$assign for $ty $($w)* {
            #[inline]
            #[track_caller]
            fn $method(&mut self, rhs: Self) {
                *self = core::ops::$trait::$name(&*self, &rhs);
            }
        }

        impl<$($g)*> core::ops::$assign<&Self> for $ty $($w)* {
            #[inline]
            #[track_caller]
            fn $method(&mut self, rhs: &Self) {
                *self = core::ops::$trait::$name(&*self, rhs);
            }
        }
    };
    ($g:tt $ty:ty, $w:tt; $($op:tt |$a:ident, $b:ident| $body:expr;)+) => {
        $($crate::operators::operators!(@$op $g $ty, $w, |$a, $b| $body);)+
    };
}
pub(crate) use operators;

/// Negate owned and borrowed values.
macro_rules! negate {
    ([$($g:tt)*] $ty:ty, [$($w:tt)*]; |$a:ident| $body:expr) => {
        impl<$($g)*> core::ops::Neg for &$ty $($w)* {
            type Output = $ty;

            #[inline]
            #[track_caller]
            fn neg(self) -> $ty {
                let $a = self;
                $body
            }
        }

        impl<$($g)*> core::ops::Neg for $ty $($w)* {
            type Output = Self;

            #[inline]
            #[track_caller]
            fn neg(self) -> Self {
                -&self
            }
        }
    };
}
pub(crate) use negate;

/// Reduce iterators of owned or borrowed terms from left to right.
macro_rules! accumulate {
    (
        @impl $trait:ident $name:ident $op:ident $method:ident
        [$($g:tt)*] $ty:ty, [$($w:tt)*], $empty:expr
    ) => {
        impl<$($g)*> core::iter::$trait for $ty $($w)* {
            fn $name<I: Iterator<Item = Self>>(iter: I) -> Self {
                iter.reduce(core::ops::$op::$method).unwrap_or_else(|| $empty)
            }
        }

        impl<'a, $($g)*> core::iter::$trait<&'a Self> for $ty $($w)* {
            fn $name<I: Iterator<Item = &'a Self>>(mut iter: I) -> Self {
                match iter.next() {
                    Some(first) => iter.fold(first.clone(), core::ops::$op::$method),
                    None => $empty,
                }
            }
        }
    };
    ([$($g:tt)*] $ty:ty, [$($w:tt)*]; $zero:expr, $one:expr) => {
        $crate::operators::accumulate!(@impl Sum sum Add add [$($g)*] $ty, [$($w)*], $zero);
        $crate::operators::accumulate!(@impl Product product Mul mul [$($g)*] $ty, [$($w)*], $one);
    };
}
pub(crate) use accumulate;

/// All arithmetic of a Copy type with checked methods. The optional last
/// group supplies the rounding mode of its products and quotients.
macro_rules! checked {
    ($g:tt $ty:ty, $w:tt; $zero:expr, $one:expr, |$x:ident| $neg:expr $(; $mode:expr)?) => {
        $crate::operators::operators! {
            $g $ty, $w;
            + |a, b| $crate::operators::check(a.checked_add(*b));
            - |a, b| $crate::operators::check(a.checked_sub(*b));
            * |a, b| $crate::operators::check(a.checked_mul(*b $(, $mode)?));
            / |a, b| $crate::operators::check(a.checked_div(*b $(, $mode)?));
            % |a, b| $crate::operators::check(a.checked_rem(*b));
        }
        $crate::operators::negate!($g $ty, $w; |$x| $crate::operators::check($neg));
        $crate::operators::accumulate!($g $ty, $w; $zero, $one);
    };
}
pub(crate) use checked;
