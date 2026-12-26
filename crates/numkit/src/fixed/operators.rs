//! Operators for fixed-point types. Products and quotients round to
//! nearest even at the scale that the checked methods select.

use super::{
    Compact64, DotNetDecimal, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric,
    NumericPrecision, Scaled96, Scaled128, Scaled256,
};
use crate::{
    Rounding::HalfEven,
    operators::{checked, one},
};

/// The checked methods of most types take a rounding mode.
macro_rules! fixed {
    ($($g:tt $ty:ty, $w:tt;)+) => {
        $(checked!($g $ty, $w; Self::ZERO, one(), |a| a.checked_neg(); HalfEven);)+
    };
}
fixed! {
    [const S: i16] Fixed32<S>, [];
    [const S: i16] Fixed64<S>, [];
    [const S: i16] Fixed96<S>, [];
    [const S: i16] Fixed128<S>, [];
    [const S: i16] Fixed256<S>, [];
    [const P: i16, const S: i16] Numeric<P, S>, [where (): NumericPrecision<P>];
    [] Compact64, [];
    [] Scaled96, [];
    [] Scaled128, [];
    [] Scaled256, [];
}
checked!([] DotNetDecimal, []; Self::ZERO, Self::ONE, |a| a.checked_neg());
