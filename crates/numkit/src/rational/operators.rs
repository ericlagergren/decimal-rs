//! Exact operators for bounded ratios. They panic when a reduced component
//! does not fit.

use super::{Rational32, Rational64, Rational128, Rational256};
use crate::operators::checked;

/// Only a minimum numerator over an odd denominator has no negation.
macro_rules! rational {
    ($($ty:ident)+) => {
        $(checked!([] $ty, []; Self::ZERO, Self::ONE, |a| $ty::ZERO.checked_sub(*a));)+
    };
}
rational!(Rational32 Rational64 Rational128 Rational256);
