//! Shifts and long division. Verus checks this file for every limb count
//! up to 1,024.
#![expect(
    clippy::indexing_slicing,
    reason = "Verus checks every index in this file, except in the table of divisors"
)]

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::power::pow,
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecShl,
        SpecShr, SpecSub, int, nat, proof, proof_decl, verus_spec,
    },
};

use super::steps::{digit, inverse, inverse_pair, scale, three_by_two, two_by_one, word};
#[cfg(verus_keep_ghost)]
use crate::{
    limb_loops::{self as loops, above, limb, run, two, whole},
    limb_steps::{self as math, base, inverts, value, weight},
};

/// Whether the value fits one word.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures z == (forall|k: int| 1 <= k < N ==> a[k] == 0),
))]
pub(crate) const fn is_word<const N: usize>(a: &[u64; N]) -> bool {
    let (mut any, mut i) = (0, 1);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant 1 <= i, i <= N || i == 1, (any == 0) == (forall|k: int| 1 <= k < i ==> a[k] == 0),
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof! { loops::either(any,a[i as int]); }
        any |= a[i];
        i += 1;
    }
    any == 0
}

/// Position of the highest set bit plus one.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires N <= 1024,
    ensures z <= 64*N, value(*a,N as int) < two(z as int),
        value(*a,N as int) == 0 ==> z == 0,
        value(*a,N as int) != 0 ==> z >= 1 && two(z-1) <= value(*a,N as int),
))]
pub(crate) const fn bits<const N: usize>(a: &[u64; N]) -> u32 {
    let mut i = N;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N, N <= 1024, forall|k: int| i <= k < N ==> a[k] == 0,
        decreases i,
    ))]
    while i > 0 {
        i -= 1;
        if a[i] != 0 {
            #[cfg(verus_keep_ghost)]
            proof! { loops::leading_bit(*a,i as int); }
            return 64 * i as u32 + 64 - a[i].leading_zeros();
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! { math::zeros(*a,0,N as int); loops::halves_of_base(0); }
    0
}

/// Two limbs as a machine integer.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires N >= 2,
    ensures z == value(a,2),
))]
pub(crate) const fn pair<const N: usize>(a: [u64; N]) -> u128 {
    #[cfg(verus_keep_ghost)]
    proof! { math::join(a[1],a[0]); loops::two_limbs(a); }
    (a[1] as u128) << 64 | a[0] as u128
}

/// Split a machine integer into two limbs.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires N >= 2,
    ensures value(z,N as int) == x, value(z,2) == x, z[0] == x as int%base(), z[1] == x as int/base(),
        forall|k: int| 2 <= k < N ==> z[k] == 0,
))]
pub(crate) const fn unpair<const N: usize>(x: u128) -> [u64; N] {
    let mut z = word(x as u64);
    z[1] = (x >> 64) as u64;
    #[cfg(verus_keep_ghost)]
    proof! { math::halves(x); loops::two_limbs(z); math::zeros(z,2,N as int); }
    z
}

/// Shift left by less than 64 bits, bringing in the top bits of a limb below.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires s < 64, N > 0,
    ensures value(z,N as int)+above(a[N-1] as int,s as int)*weight(N as int)
        == value(a,N as int)*two(s as int)+above(below as int,s as int),
))]
pub(super) const fn shift_left_bits<const N: usize>(a: [u64; N], below: u64, s: u32) -> [u64; N] {
    let (mut z, mut low, mut i) = ([0; N], below, 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N, s < 64, i == 0 ==> low == below, i > 0 ==> low == a[i-1],
            value(z,i as int)+above(low as int,s as int)*weight(i as int)
                == value(a,i as int)*two(s as int)+above(below as int,s as int),
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (z0, low0) = (z, low); }
        // Two shifts, since the first count can be 64 in one step.
        z[i] = (a[i] << s) | ((low >> 1) >> (63 - s));
        low = a[i];
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::fused(low,low0,s);
            math::frame(z0,z,i as int);
            loops::shift_step(value(z,i as int),two(s as int),value(a,i as int),above(low0 as int,s as int),
                above(low as int,s as int),low as int,z[i as int] as int,weight(i as int),above(below as int,s as int));
        }
        i += 1;
    }
    z
}

/// Shift left by less than 64 N bits, dropping the top bits.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024, shift < 64*N,
    ensures value(z,N as int) == (value(a,N as int)*two(shift as int))%weight(N as int),
))]
pub(crate) const fn shift_left<const N: usize>(a: [u64; N], shift: u32) -> [u64; N] {
    if N == 2 {
        #[cfg(verus_keep_ghost)]
        proof! { loops::shifted_pair(value(a,2) as u128,shift); math::bounded(a,2); loops::two_weight(); }
        return unpair(pair(a) << shift);
    }
    // With one limb every shift is below 64.
    let skip = if N == 1 { 0 } else { (shift / 64) as usize };
    let (mut z, mut i) = ([0; N], N);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant skip <= i <= N, skip < N, forall|k: int| 0 <= k < i ==> z[k] == 0,
            forall|k: int| i <= k < N ==> z[k] == a[k-skip],
        decreases i,
    ))]
    while i > skip {
        i -= 1;
        z[i] = a[i - skip];
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost s = shift%64;
        loops::moved(a,z,skip as int,N as int);
        loops::halves_of_base(s as int);
        let ghost y = z;
        assert(above(0,s as int) == 0);
    }
    let z = shift_left_bits(z, 0, shift % 64);
    #[cfg(verus_keep_ghost)]
    proof! { math::bounded(z,N as int); loops::shift_total(a,value(y,N as int),value(z,N as int),above(y[N-1] as int,s as int),skip as int,s as int); }
    z
}

/// Low N limbs of a shifted 2N-limb value, for a shift below 64 N.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024, shift < 64*N,
    ensures value(z,N as int) == (whole(lo,hi)/two(shift as int))%weight(N as int),
))]
pub(crate) const fn shift_right<const N: usize>(
    lo: [u64; N],
    hi: [u64; N],
    shift: u32,
) -> [u64; N] {
    if N == 2 {
        #[cfg(verus_keep_ghost)]
        proof! {
            math::bounded(lo,2);
            math::bounded(hi,2);
            loops::right_pair(value(lo,2) as u128,value(hi,2) as u128,shift);
            loops::two_weight();
        }
        // A limb index that depends on the shift would go through memory.
        let above = (pair(hi) << 1) << (127 - shift);
        return unpair(pair(lo) >> shift | above);
    }
    // With one limb every shift is below 64.
    let skip = if N == 1 { 0 } else { (shift / 64) as usize };
    let s = shift % 64;
    let (mut z, mut i) = ([0; N], 0);
    #[cfg(verus_keep_ghost)]
    proof! { assert((limb(lo,hi,skip as int)%two(s as int))*1 == limb(lo,hi,skip as int)%two(s as int)); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N <= 1024, skip < N, s < 64,
            value(z,i as int)*two(s as int)+limb(lo,hi,skip as int)%two(s as int)
                == run(lo,hi,skip as int,i as int)+(limb(lo,hi,skip+i)%two(s as int))*weight(i as int),
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost z0 = z; }
        let k = i + skip;
        let a = if k < N { lo[k] } else { hi[k - N] };
        let b = if k + 1 < N {
            lo[k + 1]
        } else if k + 1 < 2 * N {
            hi[k + 1 - N]
        } else {
            0
        };
        z[i] = (a >> s) | ((b << 1) << (63 - s));
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::fused_right(a,b,s);
            math::frame(z0,z,i as int);
            loops::right_step(value(z,i as int),two(s as int),z[i as int] as int,limb(lo,hi,skip as int)%two(s as int),
                a as int%two(s as int),b as int%two(s as int),a as int,weight(i as int),run(lo,hi,skip as int,i as int));
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { math::bounded(z,N as int); loops::right_total(lo,hi,value(z,N as int),skip as int,s as int); }
    z
}

/// A quotient with its remainder and divisor, both shifted left by the same
/// count.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Quotient<const N: usize> {
    /// The quotient, rounded down.
    pub(crate) quotient: [u64; N],
    /// The shifted remainder.
    pub(crate) rem: [u64; N],
    /// The divisor in the same units as the remainder.
    pub(crate) divisor: [u64; N],
    /// The shift.
    pub(crate) shift: u32,
}

/// Divide two words by one when hi < d. The quotient fits one word,
/// and so does the exact remainder. Recover it modulo the word radix.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires hi < d,
    ensures z.0 == (hi*base()+lo)/(d as int), z.1 == (hi*base()+lo)%(d as int),
))]
pub(crate) const fn divide_word(lo: u64, hi: u64, d: u64) -> (u64, u64) {
    let n = (hi as u128) << 64 | lo as u128;
    #[cfg(verus_keep_ghost)]
    proof! { math::join(hi,lo); loops::word_quotient(n as int,hi as int,lo as int,d as int); }
    let q = (n / d as u128) as u64;
    (q, lo.wrapping_sub(q.wrapping_mul(d)))
}

/// Whether a native division of two words by one is preferable to
/// computing an inverse. Verus checks both choices on every target.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify(external_body))]
const fn native() -> bool {
    cfg!(target_arch = "x86_64")
}

/// Long division of 2N limbs by a nonzero divisor above the high half.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024, value(m.1,N as int) < value(divisor,N as int),
    ensures loops::divided(whole(m.0,m.1),value(divisor,N as int),value(z.quotient,N as int),
        value(z.rem,N as int),value(z.divisor,N as int),z.shift as int), z.shift < 64*N,
))]
pub(crate) const fn divide<const N: usize>(
    m: ([u64; N], [u64; N]),
    divisor: [u64; N],
) -> Quotient<N> {
    let (lo, hi) = m;
    #[cfg(verus_keep_ghost)]
    proof! {
        math::bounded(lo,N as int); math::bounded(hi,N as int); math::bounded(divisor,N as int);
        loops::two_weight(); loops::halves_of_base(0);
    }
    // A one-off divisor cannot amortize building a reciprocal. Let
    // the x86-64 compiler lower the native quotient. Constant powers
    // still use their precomputed reciprocals in divide_power.
    if N == 1 && native() {
        #[cfg(verus_keep_ghost)]
        proof! { math::single(lo); math::single(hi); math::single(divisor); }
        let (q, r) = divide_word(lo[0], hi[0], divisor[0]);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|a: [u64; N]| #[trigger] value(a,1) == a[0] by { math::single(a); }
            loops::native_result(lo,hi,divisor[0] as int,q as int,r as int);
        }
        return Quotient {
            quotient: word(q),
            rem: word(r),
            divisor,
            shift: 0,
        };
    }
    if N > 2 && is_word(&divisor) {
        #[cfg(verus_keep_ghost)]
        proof! { math::zeros(divisor,1,N as int); math::single(divisor); }
        return divide_by_word((lo, hi), divisor[0]);
    }
    if N > 2 && bits(&divisor) <= 128 {
        #[cfg(verus_keep_ghost)]
        proof! { loops::two_more(value(divisor,N as int),divisor); }
        return divide_pair((lo, hi), divisor);
    }
    let shift = 64 * N as u32 - bits(&divisor);
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (dv, w, p) = (value(divisor,N as int),weight(N as int),two(shift as int));
        loops::normalized(dv,64*N-shift,shift as int);
        loops::weight_two(N as int);
        loops::split_weight(64*N,shift as int);
        loops::split_dividend(value(lo,N as int),value(hi,N as int),dv,p,two(64*N-shift),w);
        loops::small(dv*p,w);
        let ghost total = whole(lo,hi)*p;
    }
    let d = shift_left(divisor, shift);
    let low = shift_left(lo, shift);
    let mut rem = if shift == 0 {
        #[cfg(verus_keep_ghost)]
        proof! { loops::unshifted(value(lo,N as int),value(hi,N as int),w,two(64*N)); }
        hi
    } else {
        shift_right(lo, hi, 64 * N as u32 - shift)
    };
    #[cfg(verus_keep_ghost)]
    proof! { loops::top_limb(d,N as int); if N > 1 { math::join(d[N-1],d[N-2]); } }
    let v = if N == 1 {
        inverse(d[0])
    } else {
        inverse_pair((d[N - 1] as u128) << 64 | d[N - 2] as u128)
    };
    let (mut quotient, mut j) = ([0; N], N);
    #[cfg(verus_keep_ghost)]
    proof! { math::zeros(quotient,0,N as int); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant 0 < N <= 1024, j <= N, d[N-1] >= 9223372036854775808,
            value(d,N as int) == dv*p, total == whole(lo,hi)*p, dv >= 1, p >= 1,
            N == 1 ==> inverts(d[0] as int,v as int,base()*base()),
            N > 1 ==> inverts(d[N-1]*base()+d[N-2],v as int,base()*base()*base()),
            value(rem,N as int) < value(d,N as int), forall|k: int| 0 <= k < j ==> quotient[k] == 0,
            total == value(quotient,N as int)*value(d,N as int)+value(rem,N as int)*weight(j as int)+value(low,j as int),
        decreases j,
    ))]
    while j > 0 {
        j -= 1;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (q0, rem0) = (quotient, rem); }
        (quotient[j], rem) = digit(rem, low[j], &d, v, N);
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::replaced(q0,quotient,j as int,N as int);
            loops::loop_step(total,value(q0,N as int),value(d,N as int),value(rem0,N as int),low[j as int] as int,
                value(low,j as int),quotient[j as int] as int,value(rem,N as int),weight(j as int));
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        math::bounded(rem,N as int);
        loops::loop_end(total,whole(lo,hi),value(quotient,N as int),dv,value(d,N as int),value(rem,N as int),
            weight(0),value(low,0),p);
    }
    Quotient {
        quotient,
        rem,
        divisor: d,
        shift,
    }
}

/// [`divide`] for a nonzero divisor of one limb.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024, value(m.1,N as int) < d,
    ensures loops::divided(whole(m.0,m.1),d as int,value(z.quotient,N as int),
        value(z.rem,N as int),value(z.divisor,N as int),z.shift as int), z.shift < 64,
))]
pub(crate) const fn divide_by_word<const N: usize>(m: ([u64; N], [u64; N]), d: u64) -> Quotient<N> {
    let (lo, hi) = m;
    let shift = d.leading_zeros();
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (dv, p, n) = (d as int, two(shift as int), N as int);
        math::bounded(hi,n);
        loops::leading_word(d);
        loops::normalized(dv,64-shift,shift as int);
        loops::halves_of_base(64);
        loops::halves_of_base(63);
        loops::shifted_word(d,shift);
        loops::two_weight();
        loops::short(hi,1,n);
        math::single(hi);
        loops::fused(hi[0],lo[N-1],shift);
        loops::fused(0,0,shift);
        loops::room(hi[0] as int,dv,p,above(lo[N-1] as int,shift as int),base());
        let ghost total = whole(lo,hi)*p;
    }
    let d = d << shift;
    let v = inverse(d);
    let low = shift_left_bits(lo, 0, shift);
    // The high half is below the divisor.
    let mut rem = hi[0] << shift | (lo[N - 1] >> 1) >> (63 - shift);
    let (mut quotient, mut j) = ([0; N], N);
    #[cfg(verus_keep_ghost)]
    proof! {
        math::zeros(quotient,0,n);
        assert(above(0,shift as int) == 0);
        loops::joined(value(lo,n),value(hi,n),p,above(lo[N-1] as int,shift as int),value(low,n),weight(n));
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant n == N, j <= N, d >= 9223372036854775808, rem < d,
            d == dv*p, total == whole(lo,hi)*p, dv >= 1, p >= 1,
            inverts(d as int,v as int,base()*base()), forall|k: int| 0 <= k < j ==> quotient[k] == 0,
            total == value(quotient,n)*d+rem*weight(j as int)+value(low,j as int),
        decreases j,
    ))]
    while j > 0 {
        j -= 1;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (q0, rem0) = (quotient, rem); }
        if N > 2 && rem == 0 && low[j] < d {
            rem = low[j];
        } else {
            (quotient[j], rem) = two_by_one(rem, low[j], d, v);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::replaced(q0,quotient,j as int,n);
            loops::loop_step(total,value(q0,n),d as int,rem0 as int,low[j as int] as int,
                value(low,j as int),quotient[j as int] as int,rem as int,weight(j as int));
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        loops::loop_end(total,whole(lo,hi),value(quotient,n),dv,d as int,rem as int,weight(0),value(low,0),p);
        assert forall|a: [u64; N]| (forall|i: int| 1 <= i < N ==> a[i] == 0)
            implies #[trigger] value(a,n) == a[0] by { math::zeros(a,1,n); math::single(a); }
    }
    Quotient {
        quotient,
        rem: word(rem),
        divisor: word(d),
        shift,
    }
}

/// [`divide`] for a nonzero divisor of at most two limbs. Each digit then
/// takes the same time at every width.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 2 <= N <= 1024, value(m.1,N as int) < value(divisor,N as int) < base()*base(),
    ensures loops::divided(whole(m.0,m.1),value(divisor,N as int),value(z.quotient,N as int),
        value(z.rem,N as int),value(z.divisor,N as int),z.shift as int), z.shift < 128,
))]
const fn divide_pair<const N: usize>(m: ([u64; N], [u64; N]), divisor: [u64; N]) -> Quotient<N> {
    let (lo, hi) = m;
    #[cfg(verus_keep_ghost)]
    proof! {
        math::bounded(hi,N as int);
        loops::two_weight();
        loops::short(hi,2,N as int);
        loops::short(divisor,2,N as int);
    }
    let d = pair(divisor);
    let shift = d.leading_zeros();
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (dv, p, n) = (d as int, two(shift as int), N as int);
        loops::leading_pair(d);
        loops::normalized(dv,128-shift,shift as int);
        loops::weight_two(2);
        loops::shifted_two(d,shift);
        let ghost total = whole(lo,hi)*p;
    }
    let d = d << shift;
    let low = shift_left(lo, shift);
    // The high half is below the divisor, and so fits two limbs.
    let carry = (lo[N - 1] as u128) << 64 | lo[N - 2] as u128;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        math::join(lo[N-1],lo[N-2]);
        let ghost out = (carry*p)/(base()*base());
        loops::room(value(hi,n),dv,p,0,base()*base());
        loops::fused_pair(value(hi,n) as u128,carry,shift);
        loops::room(value(hi,n),dv,p,out,base()*base());
        loops::shifted_out(lo,shift as int,value(low,n));
        loops::joined(value(lo,n),value(hi,n),p,out,value(low,n),weight(n));
    }
    let mut rem = pair(hi) << shift | (carry >> 1) >> (127 - shift);
    let v = inverse_pair(d);
    let (mut quotient, mut j) = ([0; N], N);
    #[cfg(verus_keep_ghost)]
    proof! { math::zeros(quotient,0,n); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant n == N, j <= N, 2*d >= base()*base(), rem < d,
            d == dv*p, total == whole(lo,hi)*p, dv >= 1, p >= 1,
            inverts(d as int,v as int,base()*base()*base()), forall|k: int| 0 <= k < j ==> quotient[k] == 0,
            total == value(quotient,n)*d+rem*weight(j as int)+value(low,j as int),
        decreases j,
    ))]
    while j > 0 {
        j -= 1;
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost (q0, rem0) = (quotient, rem);
            math::halves(rem);
            loops::short_pair(rem,low[j as int]);
        }
        // The dividend often has fewer limbs than there is room for.
        let short = rem << 64 | low[j] as u128;
        if rem >> 64 == 0 && short < d {
            rem = short;
        } else {
            (quotient[j], rem) = three_by_two(rem, low[j], d, v);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::replaced(q0,quotient,j as int,n);
            loops::loop_step(total,value(q0,n),d as int,rem0 as int,low[j as int] as int,
                value(low,j as int),quotient[j as int] as int,rem as int,weight(j as int));
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! { loops::loop_end(total,whole(lo,hi),value(quotient,n),dv,d as int,rem as int,weight(0),value(low,0),p); }
    Quotient {
        quotient,
        rem: unpair(rem),
        divisor: unpair(d),
        shift,
    }
}

/// A power of ten prepared for long division. Unlike [`Reciprocal`], the
/// quotient can use all N limbs, and only the limbs of the divisor take part.
///
/// [`Reciprocal`]: super::Reciprocal
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(crate) struct Divisor<const N: usize> {
    /// The power of ten.
    pub(crate) power: [u64; N],
    /// The power shifted left until the top bit of its last limb is set.
    pub(crate) scaled: [u64; N],
    /// The shift, below 64.
    pub(super) shift: u32,
    /// The inverse of the leading limbs.
    pub(super) inverse: u64,
    /// The number of limbs.
    pub(super) len: usize,
}

impl<const N: usize> Divisor<N> {
    /// Prepare every power that fits N limbs.
    pub(crate) const fn table<const COUNT: usize>() -> [Self; COUNT] {
        let mut t = [Self {
            power: [0; N],
            scaled: [0; N],
            shift: 0,
            inverse: 0,
            len: 0,
        }; COUNT];
        let mut k = 0;
        while k < COUNT {
            let next = Self::power(k as u32);
            assert!(next.is_some());
            if let Some(d) = next {
                t[k] = d;
            }
            k += 1;
        }
        assert!(Self::power(COUNT as u32).is_none());
        t
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
impl<const N: usize> Divisor<N> {
    /// Prepare 10^k, unless it needs more than N limbs.
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires 0 < N <= 1024,
        ensures match z {
            Some(t) => value(t.power,N as int) == pow(10,k as nat)
                && loops::prepared(t.power,t.scaled,t.shift,t.inverse,t.len),
            None => pow(10,k as nat) >= weight(N as int),
        },
    ))]
    pub(crate) const fn power(k: u32) -> Option<Self> {
        let (mut power, mut i) = (word::<N>(1), 0);
        #[cfg(verus_keep_ghost)]
        proof! { math::zeros(power,1,N as int); math::single(power); loops::ten(0,k as nat); }
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant i <= k, value(power,N as int) == pow(10,i as nat),
            decreases k-i,
        ))]
        while i < k {
            let (next, carry) = scale(power, 10, 0);
            #[cfg(verus_keep_ghost)]
            proof! { loops::ten(i as nat,k as nat); math::bounded(next,N as int); }
            if carry != 0 {
                #[cfg(verus_keep_ghost)]
                proof! { loops::carried(value(next,N as int),carry as int,weight(N as int)); }
                return None;
            }
            power = next;
            i += 1;
        }
        let n = bits(&power);
        let len = n.div_ceil(64) as usize;
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::ten(k as nat,k as nat);
            math::bounded(power,N as int);
        }
        let shift = 64 * len as u32 - n;
        let scaled = shift_left_bits(power, 0, shift);
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::prepare(power,scaled,n as int,len as int,shift as int);
            if len > 1 { math::join(scaled[len-1],scaled[len-2]); }
        }
        let inverse = if len == 1 {
            inverse(scaled[0])
        } else {
            inverse_pair((scaled[len - 1] as u128) << 64 | scaled[len - 2] as u128)
        };
        Some(Self {
            power,
            scaled,
            shift,
            inverse,
            len,
        })
    }
}

/// Fixed scales know at compile time if normalization has supplied
/// a whole zero word. Dividing by (d,0) after saving the low word
/// uses two 2/1 steps and the same reciprocal. Keep runtime divisors
/// on the regular path to avoid an additional data-dependent branch.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires N <= 1024, loops::prepared(t.power,t.scaled,t.shift,t.inverse,t.len),
        value(m.1,N as int) < value(t.power,N as int),
    ensures loops::divided(whole(m.0,m.1),value(t.power,N as int),value(z.0,N as int),
        value(z.1,N as int),value(t.scaled,N as int),t.shift as int),
))]
pub(crate) const fn divide_fixed_power<const N: usize>(
    m: ([u64; N], [u64; N]),
    t: &Divisor<N>,
) -> ([u64; N], [u64; N]) {
    if N != 2 || t.scaled[0] != 0 {
        return divide_power(m, t);
    }
    let low = shift_left_bits(m.0, 0, t.shift);
    let high = shift_left_bits(m.1, m.0[1], t.shift);
    let d = t.scaled[1];
    #[cfg(verus_keep_ghost)]
    proof! {
        loops::prepared_start(m.0,m.1,t.power,t.scaled,low,high,t.shift as int,t.len as int);
        loops::two_limbs(low); loops::two_limbs(high); loops::two_limbs(t.scaled);
        loops::two_weight();
        math::bounded(m.1,2);
        loops::halves_of_base(t.shift as int);
        loops::even_pair(high[1] as int,high[0] as int,d as int,t.inverse as int);
    }
    let (hi, r) = two_by_one(high[1], high[0], d, t.inverse);
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost first = r; }
    let (lo, r) = two_by_one(r, low[1], d, t.inverse);
    #[cfg(verus_keep_ghost)]
    proof! {
        math::join(hi,lo);
        math::join(r,low[0]);
        loops::two_steps(value(high,2),value(low,2),high[1] as int,high[0] as int,low[1] as int,low[0] as int,
            d as int,hi as int,first as int,lo as int,r as int);
        loops::unscaled(whole(m.0,m.1),value(t.power,2),hi*base()+lo,r*base()+low[0],two(t.shift as int));
    }
    (
        unpair((hi as u128) << 64 | lo as u128),
        unpair((r as u128) << 64 | low[0] as u128),
    )
}

/// Quotient and shifted remainder. The high half must be below the power.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires loops::prepared(t.power,t.scaled,t.shift,t.inverse,t.len),
        value(m.1,N as int) < value(t.power,N as int),
    ensures loops::divided(whole(m.0,m.1),value(t.power,N as int),value(z.0,N as int),
        value(z.1,N as int),value(t.scaled,N as int),t.shift as int),
))]
pub(crate) const fn divide_power<const N: usize>(
    m: ([u64; N], [u64; N]),
    t: &Divisor<N>,
) -> ([u64; N], [u64; N]) {
    let (lo, hi) = m;
    let low = shift_left_bits(lo, 0, t.shift);
    let mut rem = shift_left_bits(hi, lo[N - 1], t.shift);
    let (mut q, mut j) = ([0; N], N);
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (n, len, p, dv) = (N as int, t.len as int, two(t.shift as int), value(t.power,N as int));
        let ghost total = whole(lo,hi)*p;
        loops::prepared_start(lo,hi,t.power,t.scaled,low,rem,t.shift as int,len);
        loops::halves_of_base(t.shift as int);
        math::bounded(hi,n);
        math::zeros(q,0,n);
    }
    // A constant length unrolls the loop of the longest divisors.
    if t.len == N {
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant j <= N, n == N, len == n, t.len == N, p >= 1, dv >= 1,
                loops::prepared(t.power,t.scaled,t.shift,t.inverse,t.len),
                value(t.scaled,n) == dv*p, total == whole(lo,hi)*p,
                value(rem,n) < value(t.scaled,n), forall|k: int| 0 <= k < j ==> q[k] == 0,
                total == value(q,n)*value(t.scaled,n)+value(rem,n)*weight(j as int)+value(low,j as int),
            decreases j,
        ))]
        while j > 0 {
            j -= 1;
            #[cfg(verus_keep_ghost)]
            proof_decl! { let ghost (q0, rem0) = (q, rem); }
            (q[j], rem) = digit(rem, low[j], &t.scaled, t.inverse, N);
            #[cfg(verus_keep_ghost)]
            proof! {
                loops::replaced(q0,q,j as int,n);
                loops::loop_step(total,value(q0,n),value(t.scaled,n),value(rem0,n),low[j as int] as int,
                    value(low,j as int),q[j as int] as int,value(rem,n),weight(j as int));
            }
        }
        #[cfg(verus_keep_ghost)]
        proof! { math::bounded(rem,n); loops::loop_end(total,whole(lo,hi),value(q,n),dv,value(t.scaled,n),value(rem,n),weight(0),value(low,0),p); }
        return (q, rem);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant j <= N, n == N, len == t.len, p >= 1, dv >= 1,
            loops::prepared(t.power,t.scaled,t.shift,t.inverse,t.len),
            value(t.scaled,n) == dv*p, value(t.scaled,len) == value(t.scaled,n), total == whole(lo,hi)*p,
            value(rem,len) < value(t.scaled,len), forall|k: int| 0 <= k < j ==> q[k] == 0,
            forall|k: int| len <= k < n ==> rem[k] == 0,
            total == value(q,n)*value(t.scaled,len)+value(rem,len)*weight(j as int)+value(low,j as int),
        decreases j,
    ))]
    while j > 0 {
        j -= 1;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (q0, rem0) = (q, rem); }
        (q[j], rem) = digit(rem, low[j], &t.scaled, t.inverse, t.len);
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::replaced(q0,q,j as int,n);
            loops::loop_step(total,value(q0,n),value(t.scaled,len),value(rem0,len),low[j as int] as int,
                value(low,j as int),q[j as int] as int,value(rem,len),weight(j as int));
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        math::bounded(rem,len);
        math::zeros(rem,len,n);
        loops::loop_end(total,whole(lo,hi),value(q,n),dv,value(t.scaled,n),value(rem,n),weight(0),value(low,0),p);
    }
    (q, rem)
}
