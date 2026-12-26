//! Extract the coefficient and rounding information at a requested shift.

use core::cmp::Ordering;

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::power::pow,
    prelude::{SpecAdd, SpecEuclideanOrRealDiv, SpecOrd, SpecSub, nat, verus_spec},
};

use super::{Value, Wide, digits, limbs};
#[cfg(verus_keep_ghost)]
use crate::limb_math::{cut, high};

impl Value {
    /// Exponent of the most significant digit.
    #[cfg_attr(verus_keep_ghost, verus_spec(a =>
        requires 1 <= self.m.digits <= 155, self.e <= i64::MAX - 155,
        ensures a == self.e + self.m.digits - 1,
    ))]
    pub(crate) const fn adjusted(self) -> i64 {
        self.e + digits(self.m) - 1
    }

    /// Drop low places with a sticky bit and the relation to a midpoint.
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        ensures n >= 0 ==> cut(high(self.m.a,0), self.tail, n as nat, high(z.0.a,0), z.1, z.2),
    ))]
    pub(crate) const fn cut(self, n: i64) -> (Wide, bool, Ordering) {
        let (q, lost, side) = limbs::cut(self.m.into_limbs(), n, self.tail);
        (Wide::from_limbs(q), lost, side)
    }

    /// Discard digits selected to leave at most 34 significant digits. Only
    /// tests still need this.
    #[cfg(any(test, verus_keep_ghost))]
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires n >= 0, high(self.m.a,0) / pow(10,n as nat) <= u128::MAX,
        ensures cut(high(self.m.a,0), self.tail, n as nat, z.0 as vstd::prelude::int, z.1, z.2),
    ))]
    pub(crate) const fn cut_significand(self, n: i64) -> (u128, bool, Ordering) {
        let (q, lost, half) = self.cut(n);
        (limbs::low(q.into_limbs()), lost, half)
    }

    /// Whether the exact input is zero, including discarded digits.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        ensures z == (high(self.m.a,0) == 0 && !self.tail),
    ))]
    pub(crate) const fn exact_zero(self) -> bool {
        #[cfg(verus_keep_ghost)]
        vstd::prelude::proof! { crate::limb_math::bounds(self.m.a); }
        matches!(limbs::narrow(self.m.into_limbs()), Some(0)) && !self.tail
    }

    /// Return None for an out-of-range quotient before rounding.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires n >= 0,
        ensures ({
            let q = high(self.m.a,0) / pow(10,n as nat);
            cut(high(self.m.a,0), self.tail, n as nat, q, z.1, z.2) &&
            z.0 == if q > u128::MAX { None } else { Some(q as u128) }
        }),
    ))]
    pub(crate) const fn cut_word(self, n: i64) -> (Option<u128>, bool, Ordering) {
        let (q, lost, half) = self.cut(n);
        (limbs::narrow(q.into_limbs()), lost, half)
    }
}
