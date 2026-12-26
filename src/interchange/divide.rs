//! Decimal128 division through a reciprocal, shared by BID and DPD.
//!
//! [`quotient`] divides nonzero finite numbers with a result away from the
//! exponent limits. The [limb kernel] answers everything else.
//!
//! [limb kernel]: super::kernel::edge::quotient
#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecOrd, SpecSub, int, proof, verus_spec};

use super::{
    encoding::Decoded as Word,
    fast::finish_division,
    kernel::{K128, Layout},
    reciprocal::{full_division, scaled_division},
};
use crate::{Kind, Rounding, Status, bounded::compact::compact_digits, limbs::pair};
#[cfg(verus_keep_ghost)]
use crate::{dispatch, kernel::shape_128, limb_rounding::ten, newton, short_division};

/// Divide two nonzero numbers. None stands for a result next to the exponent
/// limits.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires dispatch::regular(a,b), dispatch::valid(a), dispatch::valid(b), short_division::table(powers),
    ensures dispatch::direct(a,b,mode,z),
))]
const fn divided(
    a: Word,
    b: Word,
    mode: Rounding,
    narrow: bool,
    powers: &[u128; 39],
) -> Option<(Word, Status)> {
    #[cfg(verus_keep_ghost)]
    proof! { shape_128(); newton::powers(); }
    let low = pair(K128::DECADE);
    let parts = if a.coeff == b.coeff {
        #[cfg(verus_keep_ghost)]
        proof! { vstd::arithmetic::power::lemma_pow0(10); }
        (1, 0, 0)
    } else if a.coeff >= low && b.coeff >= low {
        full_division(a.coeff, b.coeff, narrow)
    } else {
        scaled_division(
            a.coeff,
            b.coeff,
            compact_digits(a.coeff),
            compact_digits(b.coeff),
            powers,
        )
    };
    let z = finish_division(a, b, parts, mode);
    #[cfg(verus_keep_ghost)]
    proof! { assert(newton::path(a,b,mode,z,parts)); }
    z
}

/// Divide, rounding once. None stands for an infinity, a NaN, a zero divisor
/// or a result next to the exponent limits.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires dispatch::valid(a), dispatch::valid(b), short_division::table(powers),
    ensures dispatch::selected(a,b,mode,z),
))]
pub(super) const fn quotient(
    a: Word,
    b: Word,
    mode: Rounding,
    narrow: bool,
    powers: &[u128; 39],
) -> Option<(Word, Status)> {
    if !matches!((a.kind, b.kind), (Kind::Finite, Kind::Finite)) || b.coeff == 0 {
        return None;
    }
    if a.coeff == 0 {
        #[cfg(verus_keep_ghost)]
        proof! { shape_128(); }
        let e = a.exp - b.exp;
        if e < K128::LOW || e > K128::HIGH {
            return None;
        }
        return Some((Word::finite(a.neg != b.neg, 0, e), Status::EMPTY));
    }
    divided(a, b, mode, narrow, powers)
}
