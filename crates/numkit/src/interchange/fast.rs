//! Single-rounding shortcuts for normal decimal128 quotients.
#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::power::pow,
    prelude::{SpecAdd, SpecEuclideanMod, SpecMul, SpecOrd, SpecSub, int, nat, proof, verus_spec},
};

use super::{
    encoding::Decoded as Word,
    kernel::{K128, Layout},
};
use crate::{Rounding, Status, limbs::pair, midpoint::round_parts};
#[cfg(verus_keep_ghost)]
use crate::{dispatch, fast_math as math, kernel::shape_128, newton, preferred, term_math};

/// Round a 34-digit coefficient with a known remainder. Etiny is normal at
/// full precision. Leave room for a carry at the top. Other cases defer to
/// the full range check on the exact input.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires newton::input(q as int), rem < d,
    ensures z.is_some() == (dispatch::bottom() <= e < dispatch::top()),
        z.is_some() ==> math::result(neg,e as int,q as int,rem as int,d as int,mode,z.unwrap()),
))]
pub(super) const fn round_reduced(
    neg: bool,
    e: i64,
    q: u128,
    rem: u128,
    d: u128,
    mode: Rounding,
) -> Option<(Word, Status)> {
    #[cfg(verus_keep_ghost)]
    proof! { shape_128(); newton::powers(); math::masks(); }
    if e < K128::LOW || e >= K128::HIGH {
        return None;
    }
    let limit = pair(K128::LIMIT);
    let Some(mut coeff) = round_parts(q, rem, d, neg, mode) else {
        return None;
    };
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

/// Round once from a proper remainder. An exact quotient can return directly
/// when no exponent adjustment is necessary.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires term_math::operand(a), term_math::operand(b),
        parts.2 <= 67, 0 < parts.0 < newton::limit(), parts.1 < b.coeff,
        parts.1 > 0 ==> newton::input(parts.0 as int),
    ensures newton::finished(a,b,parts,mode,z),
))]
pub(super) const fn finish_division(
    a: Word,
    b: Word,
    parts: (u128, u128, usize),
    mode: Rounding,
) -> Option<(Word, Status)> {
    #[cfg(verus_keep_ghost)]
    proof! { shape_128(); }
    let (q, rem, k) = parts;
    let neg = a.neg ^ b.neg;
    let e = a.exp - b.exp;
    if rem != 0 {
        return round_reduced(neg, e - k as i64, q, rem, b.coeff, mode);
    }
    let (coeff, shift) = trim_quotient(q, k);
    let exp = e - shift as i64;
    #[cfg(verus_keep_ghost)]
    proof! { assert(preferred::trimmed(q,k,coeff as int,shift as nat)); }
    if exp >= K128::NORMAL && exp <= K128::HIGH {
        Some((Word::finite(neg, coeff, exp), Status::EMPTY))
    } else {
        None
    }
}
