//! Rounding decisions on limbs. Verus checks this file for every limb count.
#![expect(
    clippy::indexing_slicing,
    reason = "Verus checks every index in this file"
)]

use core::cmp::Ordering;

#[cfg(verus_keep_ghost)]
use vstd::{
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecMul, SpecOrd, SpecSub, int, proof, proof_decl, verus_spec,
    },
};

use crate::Rounding;
#[cfg(verus_keep_ghost)]
use crate::{
    contract::increment,
    limb_decisions as decisions,
    limb_steps::{bit, value},
};

/// Last decimal digit from its residues modulo two and five. The radix
/// 2^64 is one modulo five.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N,
    ensures z == value(*a,N as int)%10,
))]
pub(crate) const fn last_digit<const N: usize>(a: &[u64; N]) -> u8 {
    // Fold the limbs with an end-around carry, then divide once.
    let (mut sum, mut c, mut i) = (a[0], false, 1);
    #[cfg(verus_keep_ghost)]
    proof! { decisions::first_residue(*a); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant 1 <= i <= N, (sum+bit(c))%5 == value(*a,i as int)%5, value(*a,i as int)%2 == a[0]%2,
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (sum0, c0) = (sum, c); }
        let (s, x) = sum.overflowing_add(a[i]);
        let (s, y) = s.overflowing_add(c as u64);
        sum = s;
        c = x | y;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(bit(c) == bit(x)+bit(y));
            decisions::residue(*a,i as int,sum0+bit(c0),sum+bit(c),bit(c));
        }
        i += 1;
    }
    let five = (sum % 5) as u8 + c as u8;
    let five = if five >= 5 { five - 5 } else { five };
    #[cfg(verus_keep_ghost)]
    proof! { decisions::residues(value(*a,N as int),five as int); }
    if five % 2 == (a[0] % 2) as u8 {
        five
    } else {
        five + 5
    }
}

/// Whether an inexact quotient rounds away from zero. The discarded part is
/// below half a unit, half a unit or above it.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N, !(below && tie),
    ensures z == increment(r,neg,value(*q,N as int),if below { Ordering::Less } else if tie { Ordering::Equal }
        else { Ordering::Greater }),
))]
pub(crate) const fn increments<const N: usize>(
    neg: bool,
    q: &[u64; N],
    below: bool,
    tie: bool,
    r: Rounding,
) -> bool {
    #[cfg(verus_keep_ghost)]
    proof! { decisions::parity(*q); }
    match r {
        Rounding::HalfEven => return (!below & !tie) | (tie & (q[0] & 1 == 1)),
        Rounding::HalfUp => return !below,
        Rounding::HalfDown => return !below & !tie,
        Rounding::HalfCeiling => return !below & !(tie & neg),
        Rounding::HalfFloor => return !below & (!tie | neg),
        _ => {}
    }
    let half = if below {
        Ordering::Less
    } else if tie {
        Ordering::Equal
    } else {
        Ordering::Greater
    };
    r.increment(neg, last_digit(q), half)
}
