//! Cuts by powers of ten with reciprocals known at compile time, and digit
//! counts. Verus checks this file for up to 1,024 limbs, and digit counts
//! for up to eight.
#![expect(
    clippy::indexing_slicing,
    reason = "Verus checks every index in this file"
)]

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::{div_mod::lemma_fundamental_div_mod, power::pow},
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecBitAnd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecOrd,
        SpecShl, SpecShr, SpecSub, View, int, nat, old, proof, proof_decl, verus_spec,
    },
    slice::SliceAdditionalSpecFns,
};

use super::{
    long_division::{bits, shift_right},
    product::{mul, mul_low},
    steps::{add, inverse, scale, sub, two_by_one, word},
};
#[cfg(verus_keep_ghost)]
use crate::{
    limb_cuts::{self as cuts, tens, triple},
    limb_loops::{self as loops, two, whole},
    limb_steps::{self as math, base, inverts, value, weight},
};

/// Stop unless the condition holds. The tables below call this at compile
/// time, where stopping rejects the program. The proofs therefore take the
/// condition for granted afterwards.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify(external_body))]
#[cfg_attr(verus_keep_ghost, verus_spec(ensures ok))]
const fn check(ok: bool) {
    assert!(ok);
}

/// Powers of ten in one word.
#[cfg_attr(verus_keep_ghost, verus_spec(ensures cuts::ten_words(TEN)))]
pub(crate) const TEN: [u64; 20] = ten_words();

/// Compute [`TEN`].
#[cfg_attr(verus_keep_ghost, verus_spec(z => ensures cuts::ten_words(z)))]
const fn ten_words() -> [u64; 20] {
    let mut table = [1; 20];
    let mut i = 1;
    #[cfg(verus_keep_ghost)]
    proof! { cuts::word_powers(); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant 1 <= i <= 20, forall|j: int| 0 <= j < i ==> table[j] == pow(10,j as nat),
        decreases 20-i,
    ))]
    while i < 20 {
        #[cfg(verus_keep_ghost)]
        proof! {
            cuts::word_powers();
            loops::ten((i-1) as nat,i as nat);
            assert(table[i-1] == pow(10,(i-1) as nat));
        }
        table[i] = table[i - 1] * 10;
        i += 1;
    }
    table
}

/// Whether all limbs are zero.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures z == (value(*a,N as int) == 0),
))]
pub(crate) const fn is_zero<const N: usize>(a: &[u64; N]) -> bool {
    let (mut any, mut i) = (0, 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N, (any == 0) == (value(*a,i as int) == 0),
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof! { loops::either(any,a[i as int]); cuts::zero_limb(*a,i as int); }
        any |= a[i];
        i += 1;
    }
    any == 0
}

/// Choose without a branch.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures value(z,N as int) == if first { value(a,N as int) } else { value(b,N as int) },
        forall|i: int| 0 <= i < N ==> z[i] == if first { a[i] } else { b[i] },
))]
pub(crate) const fn select<const N: usize>(first: bool, a: [u64; N], b: [u64; N]) -> [u64; N] {
    let (mask, mut z, mut i) = (0u64.wrapping_sub(first as u64), [0; N], 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N, mask == if first { 18446744073709551615u64 } else { 0 },
            forall|j: int| 0 <= j < i ==> z[j] == if first { a[j] } else { b[j] },
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof! { cuts::masked(a[i as int],b[i as int],mask); }
        z[i] = (a[i] & mask) | (b[i] & !mask);
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { if first { math::frame(z,a,N as int); } else { math::frame(z,b,N as int); } }
    z
}

/// Shift right by less than 64 N bits.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024, shift < 64*N,
    ensures value(z,N as int) == value(a,N as int)/two(shift as int),
))]
pub(crate) const fn unshift<const N: usize>(a: [u64; N], shift: u32) -> [u64; N] {
    let zero = [0; N];
    #[cfg(verus_keep_ghost)]
    proof! { math::zeros(zero,0,N as int); cuts::shifted_low(a,zero,shift as int); }
    shift_right(a, zero, shift)
}

/// Low 2N limbs of the product with a 2N-limb value.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024,
    ensures whole(z.0,z.1) == (value(a,N as int)*whole(b.0,b.1))%(weight(N as int)*weight(N as int)),
))]
pub(crate) const fn mul_wide<const N: usize>(
    a: [u64; N],
    b: &([u64; N], [u64; N]),
) -> ([u64; N], [u64; N]) {
    let (lo, hi) = mul(a, b.0);
    let (mid, _) = add(hi, mul_low(a, b.1), false);
    #[cfg(verus_keep_ghost)]
    proof! {
        math::bounded(lo,N as int);
        math::bounded(mid,N as int);
        cuts::wide_product(value(a,N as int),value(b.0,N as int),value(b.1,N as int),value(lo,N as int),
            value(hi,N as int),value(mid,N as int),weight(N as int));
    }
    (lo, mid)
}

/// Difference and borrow of 2N-limb values.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures ({ let x = whole(a.0,a.1)-whole(b.0,b.1);
        z.1 == (x < 0) && whole((z.0).0,(z.0).1) == if x < 0 { x+weight(N as int)*weight(N as int) } else { x } }),
))]
pub(crate) const fn sub_pair<const N: usize>(
    a: ([u64; N], [u64; N]),
    b: &([u64; N], [u64; N]),
) -> (([u64; N], [u64; N]), bool) {
    let (lo, c) = sub(a.0, b.0, false);
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost middle = c; }
    let (hi, c) = sub(a.1, b.1, c);
    #[cfg(verus_keep_ghost)]
    proof! {
        math::bounded(lo,N as int);
        math::bounded(hi,N as int);
        cuts::pair_difference(value(a.0,N as int),value(a.1,N as int),value(b.0,N as int),value(b.1,N as int),
            value(lo,N as int),value(hi,N as int),middle,c,weight(N as int));
    }
    ((lo, hi), c)
}

/// Compare two 2N-limb values.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures z == (whole(a.0,a.1) < whole(b.0,b.1)),
))]
pub(crate) const fn less<const N: usize>(
    a: ([u64; N], [u64; N]),
    b: &([u64; N], [u64; N]),
) -> bool {
    sub_pair(a, b).1
}

/// A power of ten d = 10^k with its reciprocal.
///
/// Let s = floor(log2(d)) and c = floor(2^(64 N + s) / d). For M < d × 10^p,
/// let n = floor(M / 2^s) and q = floor(n c / 2^(64 N)). Both truncations
/// round down, and the error before the last one is below
/// 2^s / d + 2 × 10^p / 2^(64 N) < 1, which [`reciprocals`] checks. The
/// quotient is therefore exact or one low, with a residual below 2 d. That
/// fits in N limbs, so that its low limbs alone correct both.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub struct Reciprocal<const N: usize> {
    /// 10^k.
    pub(crate) divisor: [u64; N],
    /// The multiplier c.
    pub(crate) factor: [u64; N],
    /// The shift s.
    pub(crate) shift: u32,
}

/// The multiplier and shift of a [`Reciprocal`] whose divisor can need 2N
/// limbs. The same bounds hold, and the residual is taken modulo 2^(128 N).
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub struct Far<const N: usize> {
    /// The multiplier c.
    pub(crate) factor: [u64; N],
    /// The shift s, which can exceed 64 N.
    pub(crate) shift: u32,
}

/// Quotient and remainder of a value and one word, with an incoming
/// remainder.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires rem < d,
    ensures rem*weight(N as int)+value(a,N as int) == value(z.0,N as int)*d+z.1, z.1 < d,
))]
pub(crate) const fn unscale<const N: usize>(a: [u64; N], d: u64, rem: u64) -> ([u64; N], u64) {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost total = rem*weight(N as int)+value(a,N as int); }
    let (mut z, mut rem, mut i) = ([0; N], rem, N);
    #[cfg(verus_keep_ghost)]
    proof! { math::zeros(z,0,N as int); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N, rem < d, forall|j: int| 0 <= j < i ==> z[j] == 0,
            total == value(z,N as int)*d+rem*weight(i as int)+value(a,i as int),
        decreases i,
    ))]
    while i > 0 {
        i -= 1;
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost (before, from) = (z, rem);
            math::join(rem,a[i as int]);
        }
        let t = (rem as u128) << 64 | a[i] as u128;
        #[cfg(verus_keep_ghost)]
        proof! {
            lemma_fundamental_div_mod(t as int,d as int);
            assert(d*(t as int/d as int) == (t as int/d as int)*d) by(nonlinear_arith);
            math::small_quotient(rem as int,a[i as int] as int,d as int,t as int/d as int,t as int%d as int,base());
        }
        z[i] = (t / d as u128) as u64;
        rem = (t % d as u128) as u64;
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::replaced(before,z,i as int,N as int);
            loops::loop_step(total,value(before,N as int),d as int,from as int,a[i as int] as int,
                value(a,i as int),z[i as int] as int,rem as int,weight(i as int));
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(rem*weight(0) == rem) by(nonlinear_arith) requires weight(0) == 1; }
    (z, rem)
}

/// 10^18, shifted until its top bit is set.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
const EIGHTEEN: u64 = 16_000_000_000_000_000_000;

/// The inverse of [`EIGHTEEN`].
#[cfg_attr(verus_keep_ghost, verus_spec(
    ensures inverts(16000000000000000000,INVERSE as int,base()*base()),
))]
const INVERSE: u64 = inverse(EIGHTEEN);

/// Split off the low 18 digits of the leading `len` limbs in place, with a
/// reciprocal known at compile time.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires len <= N,
    ensures value(*old(a),len as int) == value(*final(a),len as int)*1000000000000000000+z,
        z < 1000000000000000000, forall|i: int| len <= i < N ==> final(a)[i] == old(a)[i],
))]
pub(crate) const fn cut18<const N: usize>(a: &mut [u64; N], len: usize) -> u64 {
    let v = INVERSE;
    let mut i = len;
    let mut rem = if len == 0 { 0 } else { a[len - 1] >> 60 };
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost first = *a;
        let ghost total = 16*value(first,len as int);
        cuts::nibble_start(first,len as int);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= len <= N, rem < 16000000000000000000, total == 16*value(first,len as int),
            inverts(16000000000000000000,v as int,base()*base()),
            forall|j: int| 0 <= j < i ==> a[j] == first[j], forall|j: int| len <= j < N ==> a[j] == first[j],
            total == (value(*a,len as int)-value(first,i as int))*16000000000000000000+rem*weight(i as int)
                +cuts::below_nibble(first,i as int),
        decreases i,
    ))]
    while i > 0 {
        i -= 1;
        let low = a[i] << 4 | if i > 0 { a[i - 1] >> 60 } else { 0 };
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost (before, from) = (*a, rem);
            cuts::nibble(first,i as int,low);
        }
        (a[i], rem) = two_by_one(rem, low, EIGHTEEN, v);
        #[cfg(verus_keep_ghost)]
        proof! {
            loops::replaced(before,*a,i as int,len as int);
            cuts::nibble_step(value(before,len as int),value(first,i as int),first[i as int] as int,a[i as int] as int,
                weight(i as int));
            loops::loop_step(total,value(before,len as int)-value(first,i+1),16000000000000000000,from as int,
                low as int,cuts::below_nibble(first,i as int),a[i as int] as int,rem as int,weight(i as int));
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! { cuts::nibble_end(first,value(*a,len as int),value(first,len as int),rem); }
    rem >> 4
}

/// Compute floor(2^(64 N + shift) / 10^k), which must fit in N limbs. The
/// floor of a quotient of floors is the floor of the whole quotient.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024, shift < 128*N,
    ensures value(z,N as int) == (weight(N as int)*two(shift as int))/pow(10,k as nat),
))]
const fn invert<const N: usize>(shift: u32, k: usize) -> [u64; N] {
    let mut a = [[0; N]; 3];
    let at = (shift / 64) as usize;
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost empty = a; cuts::slot(at as int,N as int); }
    a[1 + at / N][at % N] = 1 << (shift % 64);
    let mut left = k;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost total = weight(N as int)*two(shift as int);
        cuts::single_bit(empty,a,shift);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant left <= k, triple(a) == total/pow(10,(k-left) as nat), total >= 0,
        decreases left,
    ))]
    while left > 0 {
        let step = if left > 19 { 19 } else { left };
        let d = TEN[step];
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost before = a;
            cuts::word_powers();
            assert(d == pow(10,step as nat));
        }
        let (hi, rem) = unscale(a[2], d, 0);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost r2 = rem; }
        let (mid, rem) = unscale(a[1], d, rem);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost r1 = rem; }
        let low = unscale(a[0], d, rem);
        a = [low.0, mid, hi];
        #[cfg(verus_keep_ghost)]
        proof! {
            cuts::three_parts(value(before[0],N as int),value(before[1],N as int),value(before[2],N as int),
                value(low.0,N as int),value(mid,N as int),value(hi,N as int),r2 as int,r1 as int,low.1 as int,
                d as int,weight(N as int));
            cuts::repeated(total,triple(before),triple(a),low.1 as int,(k-left) as nat,step as nat);
        }
        left -= step;
    }
    check(is_zero(&a[1]) && is_zero(&a[2]));
    #[cfg(verus_keep_ghost)]
    proof! { cuts::only_first(a); }
    a[0]
}

/// Multipliers for 10^first and the powers after it, with quotients
/// below 10^p.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024, tens(powers@), p < powers.len(), first+COUNT <= powers.len(),
    ensures forall|k: int| 0 <= k < COUNT ==> #[trigger] cuts::sound_far(z[k],first+k,p as int),
))]
pub(crate) const fn far<const N: usize, const COUNT: usize>(
    p: usize,
    first: usize,
    powers: &[([u64; N], [u64; N])],
) -> [Far<N>; COUNT] {
    let half = 64 * N as u32;
    let mut t = [Far {
        factor: [0; N],
        shift: 0,
    }; COUNT];
    // Four times the largest quotient.
    let (most, c) = scale(powers[p].0, 4, 0);
    check(c == 0 && is_zero(&powers[p].1));
    #[cfg(verus_keep_ghost)]
    proof! { cuts::four_times(powers@,p as int,value(most,N as int)); }
    let mut k = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant k <= COUNT, 0 < N <= 1024, half == 64*N, tens(powers@), first+COUNT <= powers.len(),
            value(most,N as int) == 4*pow(10,p as nat),
            forall|j: int| 0 <= j < k ==> #[trigger] cuts::sound_far(t[j],first+j,p as int),
        decreases COUNT-k,
    ))]
    while k < COUNT {
        let d = &powers[first + k];
        // The largest power of two below the divisor.
        let len = if is_zero(&d.1) {
            bits(&d.0)
        } else {
            half + bits(&d.1)
        };
        check(len > 0);
        let shift = len - 1;
        // Doubled remainders must fit.
        check(shift + 2 < 2 * half);
        // The truncated dividend loses 2^s / d, and the truncated factor
        // less than 2 × 10^p / 2^(64 N). Their sum must not exceed one for
        // the quotient to be at most one low. That holds if d exceeds 2^s
        // by at least 4 × 10^p / 2^(64 N) of 2^s.
        let zero = [0; N];
        #[cfg(verus_keep_ghost)]
        proof! {
            math::zeros(zero,0,N as int);
            cuts::power_bits(d.0,d.1,len as int);
        }
        let mut bit = (zero, zero);
        let limb = (shift / 64) as usize;
        #[cfg(verus_keep_ghost)]
        proof! { cuts::slot(limb as int,N as int); }
        if limb < N {
            bit.0[limb] = 1 << (shift % 64);
        } else {
            bit.1[limb - N] = 1 << (shift % 64);
        }
        #[cfg(verus_keep_ghost)]
        proof! { cuts::pair_bit(zero,bit.0,bit.1,shift); }
        let (over, _) = sub_pair(*d, &bit);
        let ratio = if shift < half {
            shift_right(zero, over.0, shift)
        } else {
            shift_right(over.0, over.1, shift - half)
        };
        check(!sub(ratio, most, false).1);
        let factor = invert(shift, first + k);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(whole(d.0,d.1) == pow(10,(first+k) as nat));
            loops::ten(p as nat,p as nat);
            cuts::far_margin(over.0,over.1,zero,value(ratio,N as int),whole(d.0,d.1),shift as int,pow(10,p as nat));
        }
        t[k] = Far { factor, shift };
        k += 1;
    }
    t
}

/// Quotient below 10^p and 2N-limb remainder.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024, exists|x: int| cuts::covers_far(*t,whole(divisor.0,divisor.1),x,whole(m.0,m.1)),
    ensures value(z.0,N as int) == whole(m.0,m.1)/whole(divisor.0,divisor.1),
        whole((z.1).0,(z.1).1) == whole(m.0,m.1)%whole(divisor.0,divisor.1),
))]
pub(crate) const fn split_far<const N: usize>(
    m: ([u64; N], [u64; N]),
    t: &Far<N>,
    divisor: &([u64; N], [u64; N]),
) -> ([u64; N], ([u64; N], [u64; N])) {
    let half = 64 * N as u32;
    // Move a whole half first, which leaves a shift below 64 N.
    let zero = [0; N];
    let (lo, hi) = if t.shift >= half { (m.1, zero) } else { m };
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (w, d, total) = (weight(N as int), whole(divisor.0,divisor.1), whole(m.0,m.1));
        let ghost x = choose|x: int| cuts::covers_far(*t,d,x,total);
        math::zeros(zero,0,N as int);
        math::positive(N as int);
        cuts::pair_below(m.0,m.1);
        cuts::halved_shift(m.0,m.1,zero,t.shift as int);
        cuts::estimate(total,d,t.shift as int,value(t.factor,N as int),x,w);
    }
    let product = mul(shift_right(lo, hi, t.shift % half), t.factor);
    let q = product.1;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost first = value(q,N as int);
        math::bounded(product.0,N as int);
        cuts::high_half(value(product.0,N as int),first,(total/two(t.shift as int))*value(t.factor,N as int),w);
        cuts::low_residual_of(total,0,first,d,w*w);
    }
    let (rem, _) = sub_pair(m, &mul_wide(q, divisor));
    let (fixed, low) = sub_pair(rem, divisor);
    let q = add(q, zero, !low).0;
    #[cfg(verus_keep_ghost)]
    proof! {
        math::bounded(q,N as int);
        cuts::bounded_quotient(total,d,x,first,w);
        cuts::corrected(total,d,first,value(q,N as int),whole(rem.0,rem.1),low,w);
    }
    (q, if low { rem } else { fixed })
}

/// Consecutive powers of ten, starting with one.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N,
    ensures tens(z@),
))]
pub(crate) const fn powers<const N: usize, const COUNT: usize>() -> [([u64; N], [u64; N]); COUNT] {
    let zero = [0; N];
    let mut t = [(word(1), zero); COUNT];
    let mut i = 1;
    #[cfg(verus_keep_ghost)]
    proof! { math::zeros(zero,0,N as int); cuts::first_power::<N>(); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant 1 <= i, i <= COUNT || i == 1, forall|j: int| 0 <= j < i && j < COUNT ==> cuts::is_ten(#[trigger] t[j],j),
        decreases COUNT-i,
    ))]
    while i < COUNT {
        let (lo, c) = scale(t[i - 1].0, 10, 0);
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost middle = c; assert(cuts::is_ten(t[i-1],i-1)); }
        let (hi, c) = scale(t[i - 1].1, 10, c);
        check(c == 0);
        #[cfg(verus_keep_ghost)]
        proof! { cuts::next_power(t[i-1],(lo,hi),middle as int,i as int); }
        t[i] = (lo, hi);
        i += 1;
    }
    t
}

/// Reciprocals of consecutive powers for quotients of at most p digits.
/// The first entry is a placeholder, because a cut always drops a digit.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024,
    ensures forall|k: int| 1 <= k < COUNT ==> #[trigger] cuts::sound_near(z[k],k,p as int),
))]
pub(crate) const fn reciprocals<const N: usize, const COUNT: usize>(
    p: usize,
) -> [Reciprocal<N>; COUNT] {
    let mut t = [Reciprocal {
        divisor: word(1),
        factor: [0; N],
        shift: 0,
    }; COUNT];
    let (mut d, mut limit) = (word::<N>(1), word::<N>(1));
    let mut i = 0;
    #[cfg(verus_keep_ghost)]
    proof! { cuts::one_word(d); cuts::one_word(limit); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= p, value(limit,N as int) == pow(10,i as nat),
        decreases p-i,
    ))]
    while i < p {
        let (next, c) = scale(limit, 10, 0);
        check(c == 0);
        limit = next;
        #[cfg(verus_keep_ghost)]
        proof! { loops::ten(i as nat,(i+1) as nat); }
        i += 1;
    }
    // The second error term, 2 × 10^p / 2^(64 N), is below 1/500.
    let thousand = scale(limit, 1000, 0);
    check(thousand.1 == 0);
    #[cfg(verus_keep_ghost)]
    proof! { math::bounded(thousand.0,N as int); }
    let mut k = 1;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant 1 <= k, k <= COUNT || k == 1, 0 < N <= 1024, value(d,N as int) == pow(10,(k-1) as nat),
            1000*pow(10,p as nat) < weight(N as int),
            forall|j: int| 1 <= j < k ==> #[trigger] cuts::sound_near(t[j],j,p as int),
        decreases COUNT-k,
    ))]
    while k < COUNT {
        let (next, c) = scale(d, 10, 0);
        check(c == 0);
        d = next;
        #[cfg(verus_keep_ghost)]
        proof! { loops::ten((k-1) as nat,k as nat); }
        let shift = bits(&d) - 1;
        // The residual before correction is below 2 d.
        check(shift + 1 < 64 * N as u32);
        let mut bit = [0; N];
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost empty = bit; math::zeros(bit,0,N as int); }
        bit[(shift / 64) as usize] = 1 << (shift % 64);
        // The first term, 2^s / d, is at most 499/500.
        let (small, large) = (scale(bit, 500, 0), scale(d, 499, 0));
        check(small.1 < large.1 || (small.1 == large.1 && !sub(large.0, small.0, false).1));
        #[cfg(verus_keep_ghost)]
        proof! {
            cuts::array_bit(empty,bit,shift);
            math::bounded(small.0,N as int);
            math::bounded(large.0,N as int);
            loops::ten(p as nat,p as nat);
            cuts::near_margin(value(d,N as int),shift as int,N as int,pow(10,p as nat),value(small.0,N as int),
                small.1 as int,value(large.0,N as int),large.1 as int);
        }
        t[k] = Reciprocal {
            divisor: d,
            factor: invert(shift, k),
            shift,
        };
        k += 1;
    }
    t
}

/// Quotient and remainder. The quotient must be below 10^p.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024, exists|x: int| cuts::covers_near(*t,x,whole(m.0,m.1)),
    ensures value(z.0,N as int) == whole(m.0,m.1)/value(t.divisor,N as int),
        value(z.1,N as int) == whole(m.0,m.1)%value(t.divisor,N as int),
))]
pub(crate) const fn split<const N: usize>(
    m: ([u64; N], [u64; N]),
    t: &Reciprocal<N>,
) -> ([u64; N], [u64; N]) {
    let (lo, hi) = m;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (w, d, total) = (weight(N as int), value(t.divisor,N as int), whole(lo,hi));
        let ghost x = choose|x: int| cuts::covers_near(*t,x,total);
        math::positive(N as int);
        math::bounded(lo,N as int);
        cuts::estimate(total,d,t.shift as int,value(t.factor,N as int),x,w);
    }
    let product = mul(shift_right(lo, hi, t.shift), t.factor);
    let q = product.1;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost first = value(q,N as int);
        math::bounded(product.0,N as int);
        cuts::high_half(value(product.0,N as int),first,(total/two(t.shift as int))*value(t.factor,N as int),w);
        cuts::low_residual_of(value(lo,N as int),value(hi,N as int),first,d,w);
    }
    let (rem, _) = sub(lo, mul_low(q, t.divisor), false);
    #[cfg(verus_keep_ghost)]
    proof! { math::bounded(rem,N as int); math::bounded(t.divisor,N as int); }
    let (fixed, low) = sub(rem, t.divisor, false);
    let zero = [0; N];
    let q = add(q, zero, !low).0;
    #[cfg(verus_keep_ghost)]
    proof! {
        math::zeros(zero,0,N as int);
        math::bounded(fixed,N as int);
        math::bounded(q,N as int);
        cuts::bounded_quotient(total,d,x,first,w);
        cuts::corrected(total,d,first,value(q,N as int),value(rem,N as int),low,w);
    }
    (q, select(low, rem, fixed))
}

/// Decimal digits of a nonzero 2N-limb value, given consecutive powers.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 8, tens(powers@), powers.len() > 0,
        whole(a.0,a.1) < pow(10,(powers.len()-1) as nat) || cuts::complete(N as int,powers.len() as int),
    ensures z <= powers.len(), whole(a.0,a.1) < pow(10,z as nat), z > 0 ==> pow(10,(z-1) as nat) <= whole(a.0,a.1),
        whole(a.0,a.1) < pow(10,(powers.len()-1) as nat) ==> z < powers.len(),
))]
pub(crate) const fn digits<const N: usize>(
    a: ([u64; N], [u64; N]),
    powers: &[([u64; N], [u64; N])],
) -> usize {
    let n = if is_zero(&a.1) {
        bits(&a.0)
    } else {
        64 * N as u32 + bits(&a.1)
    };
    #[cfg(verus_keep_ghost)]
    proof! { cuts::digit_estimate(a.0,a.1,n as int,powers.len() as int); }
    // 78913 / 2^18 underestimates log10(2) by less than 8e-7. Up to 1,650
    // bits the estimate is the digit count or one less. Verus checks the
    // range used here, through 1,024 bits.
    let k = ((n * 78913) >> 18) as usize;
    #[cfg(verus_keep_ghost)]
    proof! { cuts::shifted_eighteen((n*78913) as u32); assert(cuts::is_ten(powers[k as int],k as int)); }
    k + !less(a, &powers[k]) as usize
}
