//! Single-rounding shortcuts for normal coefficients and overflow.
use core::cmp::Ordering;

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::power::pow,
    prelude::{SpecOrd, nat, proof, verus_spec},
};

use super::encoding::{Decoded as Word, Format};
use crate::{Kind, Rounding, Status, midpoint::round_parts};
#[cfg(verus_keep_ghost)]
use crate::{contract, fast_math as math};

impl Format {
    /// First coefficient that requires a carry.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires contract::format(self),
        ensures z == pow(10,self.p as nat), 10 <= z, self.p <= 16 ==> z <= u64::MAX,
    ))]
    const fn precision_limit(self) -> u128 {
        #[cfg(verus_keep_ghost)]
        proof! { math::limits(); }
        match self.p {
            7 => 10_000_000,
            16 => 10_000_000_000_000_000,
            25 => 10_000_000_000_000_000_000_000_000,
            _ => 10_000_000_000_000_000_000_000_000_000_000_000,
        }
    }

    /// Directed overflow can return the largest finite value. Every
    /// overflow also signals rounded and inexact, even for an exact sum.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires contract::format(self),
        ensures math::overflow(self,neg,r,z),
    ))]
    pub(super) const fn overflow(self, neg: bool, r: Rounding) -> (Word, Status) {
        #[cfg(verus_keep_ghost)]
        proof! { math::masks(); }
        let z = if r.increment(neg, 9, Ordering::Greater) {
            Word::special(neg, Kind::Infinite)
        } else {
            Word::finite(neg, self.precision_limit() - 1, self.etop())
        };
        (
            z,
            Status(Status::OVERFLOW.0 | Status::INEXACT.0 | Status::ROUNDED.0),
        )
    }

    /// Round a p-digit coefficient with a known remainder. Etiny is
    /// normal at full precision. Leave room for a carry at the top.
    /// Other cases defer to the full range check on the exact input.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires math::reduced(self,q), rem < d,
        ensures z.is_some() == (contract::bottom(self) <= e < contract::top(self)),
            z.is_some() ==> math::result(self,neg,e,q,rem,d,mode,z.unwrap()),
    ))]
    pub(super) fn round_reduced(
        self,
        neg: bool,
        e: i64,
        q: u128,
        rem: u128,
        d: u128,
        mode: Rounding,
    ) -> Option<(Word, Status)> {
        if e < self.etiny() || e >= self.etop() {
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof! { math::masks(); }
        let limit = self.precision_limit();
        let mut coeff = round_parts(q, rem, d, neg, mode)?;
        let mut exp = e;
        if coeff == limit {
            coeff /= 10;
            exp += 1;
        }
        let flags = if rem == 0 {
            Status::ROUNDED
        } else {
            Status(Status::ROUNDED.0 | Status::INEXACT.0)
        };
        Some((Word::finite(neg, coeff, exp), flags))
    }

    /// The smaller formats can keep the quotient in one machine word.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires self.p <= 16, math::reduced(self,q as u128), 0 < rem < d,
            contract::bottom(self) <= e < contract::top(self),
        ensures math::result(self,neg,e,q as u128,rem,d,r,z),
    ))]
    pub(super) const fn round_inexact(
        self,
        neg: bool,
        mut e: i64,
        mut q: u64,
        rem: u128,
        d: u128,
        r: Rounding,
    ) -> (Word, Status) {
        #[cfg(verus_keep_ghost)]
        proof! { math::masks(); }
        let limit = self.precision_limit();
        let half = crate::midpoint::compare_half(rem, d);
        if r.increment(neg, (q % 10) as u8, half) {
            q += 1;
            if q as u128 == limit {
                q /= 10;
                e += 1;
            }
        }
        (
            Word::finite(neg, q as u128, e),
            Status(Status::ROUNDED.0 | Status::INEXACT.0),
        )
    }
}
