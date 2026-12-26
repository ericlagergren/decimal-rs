//! Rounding of quotients to a precision and an exponent range. Verus checks
//! this file for up to eight limbs, and all but [`round`] for any number.
#![expect(
    clippy::indexing_slicing,
    reason = "Verus checks every index in this file"
)]

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::power::pow,
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg, SpecOrd,
        SpecSub, View, int, nat, proof, proof_decl, verus_spec,
    },
    slice::SliceAdditionalSpecFns,
};

use super::{
    cuts::{Reciprocal, digits, is_zero, split},
    decisions::increments,
    steps::{add, double, sub},
};
use crate::{Rounding, Status};
#[cfg(verus_keep_ghost)]
use crate::{
    limb_cuts as cuts,
    limb_loops::whole,
    limb_nearest::{self as near, away, rounded, valid},
    limb_steps::{self as math, bit, value, weight},
};

/// Round a quotient by its remainder, given whether that is nonzero. If twice
/// the divisor is known to fit N limbs, the carry can be skipped.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires N > 0, value(rem,N as int) < value(*divisor,N as int), lost == (value(rem,N as int) != 0), value(q,N as int)+1 < weight(N as int),
        fits ==> 2*value(*divisor,N as int) <= weight(N as int),
    ensures value(z,N as int) == value(q,N as int)
        +bit(lost && away(r,neg,value(q,N as int),near::side(value(rem,N as int),value(*divisor,N as int)))),
))]
pub(crate) const fn nearest<const N: usize>(
    neg: bool,
    q: [u64; N],
    rem: [u64; N],
    divisor: &[u64; N],
    lost: bool,
    fits: bool,
    r: Rounding,
) -> [u64; N] {
    let (twice, carry) = double(rem, false);
    let (gap, below) = sub(twice, *divisor, false);
    let tie = is_zero(&gap);
    #[cfg(verus_keep_ghost)]
    proof! {
        cuts::units(weight(N as int));
        math::bounded(twice,N as int);
        math::bounded(gap,N as int);
        math::bounded(*divisor,N as int);
    }
    let (below, tie) = if fits {
        (below, tie)
    } else {
        (below & !carry, tie & !carry)
    };
    let zero = [0; N];
    // Random digits make this unpredictable, so avoid a branch.
    let up = lost & increments(neg, &q, below, tie, r);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(below == (2*value(rem,N as int) < value(*divisor,N as int)));
        assert(tie == (2*value(rem,N as int) == value(*divisor,N as int)));
        math::zeros(zero,0,N as int);
        math::bounded(q,N as int);
    }
    let z = add(q, zero, up).0;
    #[cfg(verus_keep_ghost)]
    proof! { math::bounded(z,N as int); }
    z
}

/// Precision and largest exponent of a format, with its tables.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Limits<'a, const N: usize> {
    /// Precision in digits.
    pub(crate) p: usize,
    /// Largest exponent. The smallest is zero.
    pub(crate) top: i64,
    /// Consecutive powers of ten.
    pub(crate) ten: &'a [([u64; N], [u64; N])],
    /// Reciprocals for cuts to at least this precision.
    pub(crate) cut: &'a [Reciprocal<N>],
    /// One past the largest coefficient.
    pub(crate) limit: [u64; N],
    /// Smallest coefficient with every digit.
    pub(crate) decade: [u64; N],
}

/// A magnitude rounded to a format.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Rounded<const N: usize> {
    /// Coefficient below the limit.
    pub(crate) coeff: [u64; N],
    /// Exponent.
    pub(crate) exp: i64,
    /// Conditions, unless the exponent overflows.
    pub(crate) flags: Status,
    /// Whether the exponent exceeds the largest one.
    pub(crate) over: bool,
}

/// Round a magnitude times 10^exp once. None stands for an exponent out of
/// range without rounding, or below zero after it.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 8, valid(*f), -near::FAR <= exp <= near::FAR,
        whole(m.0,m.1) < pow(10,(f.p+f.cut.len()-1) as nat),
    ensures near::outcome(*f,neg,whole(m.0,m.1),exp as int,r,z),
))]
pub(crate) const fn round<const N: usize>(
    neg: bool,
    m: ([u64; N], [u64; N]),
    exp: i64,
    r: Rounding,
    f: &Limits<'_, N>,
) -> Option<Rounded<N>> {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (v, w, one) = (whole(m.0,m.1), weight(N as int), pow(10,f.p as nat));
        math::bounded(m.0,N as int);
        math::bounded(m.1,N as int);
        math::bounded(f.limit,N as int);
        cuts::units(w);
        near::high_part(value(m.0,N as int),value(m.1,N as int),w);
    }
    if is_zero(&m.1) && sub(m.0, f.limit, false).1 {
        // A short coefficient can be subnormal below exponent P - 1. The
        // exponent of an exact product can be below Etiny.
        if exp > f.top || exp < 0 {
            return None;
        }
        // The smallest normal coefficient at this quantum is 10^(P - 1 - exp).
        #[cfg(verus_keep_ghost)]
        proof! { near::subnormal(*f,v,exp as int); }
        let flags = if exp < f.p as i64 - 1
            && !is_zero(&m.0)
            && sub(m.0, f.ten[f.p - 1 - exp as usize].0, false).1
        {
            Status::SUBNORMAL
        } else {
            Status::EMPTY
        };
        return Some(Rounded {
            coeff: m.0,
            exp,
            flags,
            over: false,
        });
    }
    // At most P + 2 digits are dropped. A full coefficient is normal at
    // every exponent. At the top only a carry can still cause overflow.
    #[cfg(verus_keep_ghost)]
    proof! { near::table_reaches(*f); }
    let len = digits(m, f.ten);
    #[cfg(verus_keep_ghost)]
    proof! { near::cut_range(v,f.p as int,f.cut.len() as int,len as int); }
    let cut = len - f.p;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (d, start) = (pow(10,cut as nat), exp as int);
        near::selected(*f,cut as int,v);
        near::settled(neg,v,d,r,pow(10,(f.p-1) as nat),one);
        assert(exp+cut < 0 ==> near::long(*f,neg,v,exp as int,r,cut as int,None));
    }
    let mut exp = exp + cut as i64;
    if exp > f.top {
        let z = Some(Rounded {
            coeff: f.decade,
            exp,
            flags: Status::EMPTY,
            over: true,
        });
        #[cfg(verus_keep_ghost)]
        proof! { assert(near::long(*f,neg,v,start,r,cut as int,z)); }
        return z;
    }
    if exp < 0 {
        return None;
    }
    let t = &f.cut[cut];
    let (mut q, rem) = split(m, t);
    let mut flags = Status::ROUNDED;
    if !is_zero(&rem) {
        flags = Status(Status::ROUNDED.0 | Status::INEXACT.0);
        #[cfg(verus_keep_ghost)]
        proof! { math::bounded(rem,N as int); }
        q = nearest(neg, q, rem, &t.divisor, true, true, r);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost full = q; math::bounded(q,N as int); }
        let gap = sub(q, f.limit, false).0;
        #[cfg(verus_keep_ghost)]
        proof! { math::bounded(gap,N as int); }
        if is_zero(&gap) {
            q = f.decade;
            exp += 1;
            if exp > f.top {
                let z = Some(Rounded {
                    coeff: q,
                    exp,
                    flags,
                    over: true,
                });
                #[cfg(verus_keep_ghost)]
                proof! { assert(near::long(*f,neg,v,start,r,cut as int,z)); }
                return z;
            }
        }
    }
    let z = Some(Rounded {
        coeff: q,
        exp,
        flags,
        over: false,
    });
    #[cfg(verus_keep_ghost)]
    proof! { assert(near::long(*f,neg,v,start,r,cut as int,z)); }
    z
}
