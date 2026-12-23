//! Single-rounding shortcuts for normal coefficients and overflow.
use core::cmp::Ordering;

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::power::pow,
    prelude::{SpecAdd, SpecEuclideanMod, SpecMul, SpecOrd, SpecSub, int, nat, proof, verus_spec},
};

use super::encoding::{Decoded as Word, Format};
use crate::{Kind, Rounding, Status, midpoint::round_parts};
#[cfg(verus_keep_ghost)]
use crate::{contract, fast_math as math, newton, preferred, term_math};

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

/// Remove at most the places introduced by division. A nonzero
/// decimal128 coefficient has at most 33 trailing zeros.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < a < newton::limit(),
    ensures 0 < z.0 <= a, z.1 <= shift,
        a == z.0 as int*pow(10,(shift-z.1) as nat),
        z.1 > 0 ==> z.0 as int%10 != 0,
))]
const fn trim_quotient(a: u128, shift: usize) -> (u128, usize) {
    let mut q = a;
    let mut k = shift;
    let mut n = 32usize;
    #[cfg(verus_keep_ghost)]
    proof! { preferred::start(a as int,shift as nat); vstd::arithmetic::power::lemma_pow0(10); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            n == 32 || n == 16 || n == 8 || n == 4 || n == 2 || n == 1,
            0 < q <= a < newton::limit(), k <= shift,
            a == q as int*pow(10,(shift-k) as nat),
            preferred::stopped(q as int,k as nat,n as nat+n as nat),
        decreases n,
    ))]
    loop {
        let d = crate::midpoint::power_of_ten(n as u32);
        if k >= n && q.is_multiple_of(d) {
            #[cfg(verus_keep_ghost)]
            proof! { preferred::remove(a as int,shift as nat,q as int,k as nat,n as nat); }
            q /= d;
            k -= n;
        }
        if n == 1 {
            #[cfg(verus_keep_ghost)]
            proof! { vstd::arithmetic::power::lemma_pow1(10); }
            return (q, k);
        }
        n /= 2;
    }
}

impl Format {
    /// Round once from a proper remainder. An exact quotient can
    /// return directly when no exponent adjustment is necessary.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires contract::format(self), self.p == 34,
            term_math::operand(a), term_math::operand(b),
            parts.2 <= 67, 0 < parts.0 < newton::limit(), parts.1 < b.coeff,
            parts.1 > 0 ==> newton::input(parts.0 as int),
        ensures newton::finished(self,a,b,parts,mode,z),
    ))]
    pub(super) fn finish_division128(
        self,
        a: Word,
        b: Word,
        parts: (u128, u128, usize),
        mode: Rounding,
    ) -> Option<(Word, Status)> {
        let (q, rem, k) = parts;
        let neg = a.neg ^ b.neg;
        let e = a.exp - b.exp;
        if rem != 0 {
            #[cfg(verus_keep_ghost)]
            proof! { math::limits(); }
            return self.round_reduced(neg, e - k as i64, q, rem, b.coeff, mode);
        }
        let (coeff, shift) = trim_quotient(q, k);
        let exp = e - shift as i64;
        #[cfg(verus_keep_ghost)]
        proof! { assert(preferred::trimmed(q,k,coeff as int,shift as nat)); }
        if exp >= 1 - self.emax && exp <= self.etop() {
            Some((Word::finite(neg, coeff, exp), Status::EMPTY))
        } else {
            None
        }
    }
}
