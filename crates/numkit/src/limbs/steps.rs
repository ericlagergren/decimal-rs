//! Carry loops and single steps of long division. Verus checks this file
//! for every limb count.
#![expect(
    clippy::indexing_slicing,
    reason = "Verus checks every index in this file"
)]

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::div_mod::lemma_fundamental_div_mod,
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecBitAnd, SpecBitOr, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg,
        SpecOrd, SpecShl, SpecShr, SpecSub, int, proof, proof_decl, verus_spec,
    },
};

#[cfg(verus_keep_ghost)]
use crate::{
    limb_decisions as decisions,
    limb_steps::{self as math, base, bit, brought, inverts, value, weight},
};

/// Widen one word.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires N > 0,
    ensures z[0] == x, forall|i: int| 1 <= i < N ==> z[i] == 0,
))]
pub(crate) const fn word<const N: usize>(x: u64) -> [u64; N] {
    let mut z = [0; N];
    z[0] = x;
    z
}

/// Sum and carry.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures value(a,N as int)+value(b,N as int)+bit(carry) == value(z.0,N as int)+bit(z.1)*weight(N as int),
        forall|n: int| 0 <= n <= N ==> {
            let c = #[trigger] value(a,n)+value(b,n)+bit(carry)-value(z.0,n);
            c == 0 || c == weight(n)
        },
))]
pub(crate) const fn add<const N: usize>(a: [u64; N], b: [u64; N], carry: bool) -> ([u64; N], bool) {
    let (mut z, mut c, mut i) = ([0; N], carry, 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N,
            value(a,i as int)+value(b,i as int)+bit(carry) == value(z,i as int)+bit(c)*weight(i as int),
            forall|n: int| 0 <= n <= i ==> {
                let c = #[trigger] value(a,n)+value(b,n)+bit(carry)-value(z,n);
                c == 0 || c == weight(n)
            },
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (old, from) = (z, c); }
        let (s, x) = a[i].overflowing_add(b[i]);
        let (s, y) = s.overflowing_add(c as u64);
        z[i] = s;
        c = x | y;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|n: int| 0 <= n <= i implies value(z,n) == value(old,n) by { math::frame(old,z,n); }
            assert(bit(c) == bit(x)+bit(y));
            math::column(value(z,i as int),weight(i as int),a[i as int]+b[i as int],s as int,bit(from),bit(c));
            assert((a[i as int]+b[i as int])*weight(i as int) == a[i as int]*weight(i as int)+b[i as int]*weight(i as int))
                by(nonlinear_arith);
        }
        i += 1;
    }
    (z, c)
}

/// Difference and borrow. The borrow alone is the comparison a < b.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures value(a,N as int)-value(b,N as int)-bit(borrow) == value(z.0,N as int)-bit(z.1)*weight(N as int),
        z.1 == (value(a,N as int) < value(b,N as int)+bit(borrow)),
))]
pub(crate) const fn sub<const N: usize>(
    a: [u64; N],
    b: [u64; N],
    borrow: bool,
) -> ([u64; N], bool) {
    let (mut z, mut c, mut i) = ([0; N], borrow, 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N,
            value(a,i as int)-value(b,i as int)-bit(borrow) == value(z,i as int)-bit(c)*weight(i as int),
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (old, from) = (z, c); }
        let (s, x) = a[i].overflowing_sub(b[i]);
        let (s, y) = s.overflowing_sub(c as u64);
        z[i] = s;
        c = x | y;
        #[cfg(verus_keep_ghost)]
        proof! {
            math::frame(old,z,i as int);
            assert(bit(c) == bit(x)+bit(y));
            math::column(value(z,i as int),weight(i as int),a[i as int]-b[i as int],s as int,-bit(from),-bit(c));
            assert((a[i as int]-b[i as int])*weight(i as int) == a[i as int]*weight(i as int)-b[i as int]*weight(i as int))
                by(nonlinear_arith);
            math::signs(bit(from),weight(i as int));
            math::signs(bit(c),weight(i as int)*base());
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { math::bounded(z,N as int); }
    (z, c)
}

/// Double, shifting in a low bit. Also return the bit shifted out.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures value(z.0,N as int)+bit(z.1)*weight(N as int) == 2*value(a,N as int)+bit(low),
))]
pub(crate) const fn double<const N: usize>(a: [u64; N], low: bool) -> ([u64; N], bool) {
    let (mut z, mut c, mut i) = ([0; N], low as u64, 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N, c <= 1, value(z,i as int)+c*weight(i as int) == 2*value(a,i as int)+bit(low),
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost (old, from) = (z, c); }
        z[i] = a[i] << 1 | c;
        c = a[i] >> 63;
        #[cfg(verus_keep_ghost)]
        proof! {
            decisions::doubled(a[i as int],from);
            math::frame(old,z,i as int);
            math::column(value(z,i as int),weight(i as int),2*a[i as int],z[i as int] as int,from as int,c as int);
            assert((2*a[i as int])*weight(i as int) == 2*(a[i as int]*weight(i as int))) by(nonlinear_arith);
        }
        i += 1;
    }
    (z, c != 0)
}

/// Compute a × d + c, and the limb carried out.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures value(a,N as int)*d+c == value(z.0,N as int)+z.1*weight(N as int),
))]
pub(crate) const fn scale<const N: usize>(a: [u64; N], d: u64, c: u64) -> ([u64; N], u64) {
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost first = c; }
    let (mut z, mut c, mut i) = ([0; N], c, 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N, value(a,i as int)*d+first == value(z,i as int)+c*weight(i as int),
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost (old, from) = (z, c);
            math::product(a[i as int] as int,d as int,base());
        }
        let t = a[i] as u128 * d as u128 + c as u128;
        z[i] = t as u64;
        c = (t >> 64) as u64;
        #[cfg(verus_keep_ghost)]
        proof! {
            math::halves(t);
            math::frame(old,z,i as int);
            math::column(value(z,i as int),weight(i as int),a[i as int]*d,z[i as int] as int,from as int,c as int);
            math::spread(value(a,i as int),a[i as int] as int,weight(i as int),d as int);
        }
        i += 1;
    }
    (z, c)
}

/// First approximations of [`inverse`], indexed by the top nine bits.
#[cfg_attr(verus_keep_ghost, verus_spec(ensures math::seeds(SEED)))]
const SEED: [u16; 256] = seeds();

/// Compute [`SEED`].
#[cfg_attr(verus_keep_ghost, verus_spec(z => ensures math::seeds(z)))]
const fn seeds() -> [u16; 256] {
    let mut t = [0; 256];
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= 256, forall|j: int| 0 <= j < i ==> t[j] == 523520int/(256+j),
        decreases 256-i,
    ))]
    while i < 256 {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(523520int/(256+i as int) <= 2045) by(nonlinear_arith) requires 0 <= i;
        }
        t[i] = (0x7fd00 / (256 + i as u32)) as u16;
        i += 1;
    }
    t
}

/// Compute floor((2^128 - 1) / d) - 2^64 for a divisor with its top bit
/// set. See Möller and Granlund, Improved division by invariant integers,
/// algorithm 2.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires d >= 9223372036854775808,
    ensures inverts(d as int,z as int,base()*base()),
))]
pub(crate) const fn inverse(d: u64) -> u64 {
    #[cfg(verus_keep_ghost)]
    proof! {
        math::fields(d);
        math::seed((d >> 55) as int,(d >> 24)+1,523520int/((d >> 55) as int));
    }
    let odd = d & 1;
    let v0 = SEED[(d >> 55) as usize - 256] as u64;
    let d40 = (d >> 24) + 1;
    let d63 = (d >> 1) + odd;
    #[cfg(verus_keep_ghost)]
    proof! {
        math::first_words(v0,d40);
        math::first(v0 as int,d40 as int,(v0*v0*d40)/1099511627776,2048*v0-(v0*v0*d40)/1099511627776-1);
    }
    let v1 = (v0 << 11) - ((v0 * v0 * d40) >> 40) - 1;
    #[cfg(verus_keep_ghost)]
    proof! {
        let e = 1152921504606846976-v1*d40;
        math::second(d as int,d40 as int,v1 as int,(v1*e)/140737488355328,8192*v1+(v1*e)/140737488355328);
        math::second_words(v1,d40);
    }
    let v2 = (v1 << 13) + ((v1 * ((1 << 60) - v1 * d40)) >> 47);
    let e = ((v2 >> 1) & 0u64.wrapping_sub(odd)).wrapping_sub(v2.wrapping_mul(d63));
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost half = (math::two97()-v2*d)/2;
        let ghost third = math::pow31()*v2+(v2*half)/36893488147419103232;
        math::residual(d,v2,odd,d63,e);
        math::third(d as int,v2 as int,half,(v2*half)/36893488147419103232,third);
        math::third_words(v2,e,third);
    }
    let v3 = (v2 << 31).wrapping_add(((v2 as u128 * e as u128) >> 65) as u64);
    #[cfg(verus_keep_ghost)]
    proof! {
        math::product(v3 as int,d as int,base());
        math::last(d as int,third,v3*d+d);
    }
    let t = v3 as u128 * d as u128 + d as u128;
    #[cfg(verus_keep_ghost)]
    proof! { math::halves(t); }
    v3.wrapping_sub(((t >> 64) as u64).wrapping_add(d))
}

/// The inverse for dividing three words by two, floor((2^192 - 1) / d) -
/// 2^64. See algorithm 6 in the same article.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 2*d >= base()*base(),
    ensures inverts(d as int,z as int,base()*base()*base()),
))]
pub(crate) const fn inverse_pair(d: u128) -> u64 {
    let (d1, d0) = ((d >> 64) as u64, d as u64);
    #[cfg(verus_keep_ghost)]
    proof! { math::halves(d); }
    let mut v = inverse(d1);
    let (mut p, carry) = d1.wrapping_mul(v).overflowing_add(d0);
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (v0, p0) = (v, p);
        math::low_product(v as int,d1 as int,d0 as int,(d1*v)%base());
        math::mask(d1,0);
        math::mask(d1,18446744073709551615);
    }
    // Both corrections are common, so avoid branches.
    let again = carry & (p >= d1);
    v = v.wrapping_sub(carry as u64 + again as u64);
    p = p.wrapping_sub(d1 & 0u64.wrapping_sub(carry as u64));
    p = p.wrapping_sub(d1 & 0u64.wrapping_sub(again as u64));
    #[cfg(verus_keep_ghost)]
    proof! {
        math::corrected(v0 as int,d1 as int,d0 as int,bit(carry)+bit(again),p0 as int,carry,v as int,p as int);
        math::product(v as int,d0 as int,base());
    }
    let t = v as u128 * d0 as u128;
    #[cfg(verus_keep_ghost)]
    proof! {
        math::halves(t);
        math::finish(v as int,d1 as int,d0 as int,p as int,t as int);
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! { let ghost before = p; }
    let (p, carry) = p.overflowing_add((t >> 64) as u64);
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost x = before*base()+t-base()*base();
        assert(carry == (x >= 0));
        assert(carry ==> p*base()+(t as u64) == x);
    }
    if carry {
        v = v.wrapping_sub(1);
        #[cfg(verus_keep_ghost)]
        proof! { math::join(p,t as u64); }
        if (p as u128) << 64 | t as u64 as u128 >= d {
            v = v.wrapping_sub(1);
        }
    }
    v
}

/// Quotient and remainder of (u, low) / d, for u < d and the inverse of d.
/// Algorithm 4.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires d >= 9223372036854775808, u < d, inverts(d as int,v as int,base()*base()),
    ensures u*base()+low == z.0*d+z.1, z.1 < d,
))]
pub(super) const fn two_by_one(u: u64, low: u64, d: u64, v: u64) -> (u64, u64) {
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        math::product(v as int,u as int,base());
        math::join(u,low);
        let ghost n = (v+base())*u+low;
        assert(n == v*u+(u*base()+low)) by(nonlinear_arith) requires n == (v+base())*u+low;
        lemma_fundamental_div_mod(n,base());
        let ghost first = n/base();
        math::estimate_word(u as int,low as int,d as int,v as int,first,n%base());
        math::estimate_fits(first,n%base(),base());
        let ghost r = u*base()+low-(first+1)*d;
        math::neighbors(u*base()+low,first,d as int);
    }
    let t = v as u128 * u as u128;
    let t = t.wrapping_add((u as u128) << 64 | low as u128);
    #[cfg(verus_keep_ghost)]
    proof! { math::halves(t); assert(t == n); }
    let mut q = ((t >> 64) as u64).wrapping_add(1);
    let mut rem = low.wrapping_sub(q.wrapping_mul(d));
    #[cfg(verus_keep_ghost)]
    proof! { math::word_residual(u as int,low as int,first,q as int,d as int,rem as int); }
    // Taken about half the time, so avoid a branch.
    let high = 0u64.wrapping_sub((rem > t as u64) as u64);
    #[cfg(verus_keep_ghost)]
    proof! { math::mask(d,high); }
    q = q.wrapping_add(high);
    rem = rem.wrapping_add(high & d);
    #[cfg(verus_keep_ghost)]
    proof! {
        if rem < d {
            if high == 0 { math::small_quotient(u as int,low as int,d as int,first+1,rem as int,base()); }
        } else if high == 0 {
            math::small_quotient(u as int,low as int,d as int,first+2,rem-d,base());
        } else {
            math::small_quotient(u as int,low as int,d as int,first+1,rem-d,base());
        }
    }
    if rem >= d {
        rare();
        q = q.wrapping_add(1);
        rem -= d;
    }
    (q, rem)
}

/// Mark a branch as unlikely.
#[cold]
#[inline(always)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
const fn rare() {}

/// Quotient and remainder of (u, low) / d, for u < d and the inverse of d.
/// Algorithm 5.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 2*d >= base()*base(), u < d, inverts(d as int,v as int,base()*base()*base()),
    ensures u*base()+low == z.0*d+z.1, z.1 < d,
))]
pub(crate) const fn three_by_two(u: u128, low: u64, d: u128, v: u64) -> (u64, u128) {
    let (d1, d0) = ((d >> 64) as u64, d as u64);
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        math::halves(d);
        math::halves(u);
        let ghost (h, l) = (u as int/base(),u as int%base());
        math::product(v as int,h,base());
        let ghost n = (v+base())*h+l;
        assert(n == v*h+u) by(nonlinear_arith) requires n == (v+base())*h+l, u == h*base()+l;
        lemma_fundamental_div_mod(n,base());
        let ghost first = n/base();
        math::estimate_pair(h,l,low as int,d1 as int,d0 as int,v as int,first,n%base());
        math::estimate_fits(first,n%base(),base());
        let ghost r = u*base()+low-(first+1)*d;
        math::neighbors(u*base()+low,first,d as int);
    }
    let t = (v as u128 * (u >> 64)).wrapping_add(u);
    #[cfg(verus_keep_ghost)]
    proof! { assert(t == n); math::halves(t); }
    let mut q = (t >> 64) as u64;
    let r1 = (u as u64).wrapping_sub(q.wrapping_mul(d1));
    #[cfg(verus_keep_ghost)]
    proof! {
        math::product(d0 as int,q as int,base());
        math::join(r1,low);
    }
    let mut rem = ((r1 as u128) << 64 | low as u128)
        .wrapping_sub(d0 as u128 * q as u128)
        .wrapping_sub(d);
    #[cfg(verus_keep_ghost)]
    proof! {
        math::pair_residual(h,l,low as int,q as int,d1 as int,d0 as int,r1 as int,rem as int);
        math::halves(rem);
        math::high_word(rem as int,n%base());
    }
    q = q.wrapping_add(1);
    let high = 0u64.wrapping_sub(((rem >> 64) as u64 >= t as u64) as u64);
    #[cfg(verus_keep_ghost)]
    proof! {
        math::mask(d1,high);
        math::mask(d0,high);
        math::join(high & d1,high & d0);
    }
    q = q.wrapping_add(high);
    rem = rem.wrapping_add(((high & d1) as u128) << 64 | (high & d0) as u128);
    #[cfg(verus_keep_ghost)]
    proof! {
        if rem < d {
            if high == 0 { math::small_quotient(u as int,low as int,d as int,first+1,rem as int,base()); }
        } else if high == 0 {
            math::small_quotient(u as int,low as int,d as int,first+2,rem-d,base());
        } else {
            math::small_quotient(u as int,low as int,d as int,first+1,rem-d,base());
        }
    }
    if rem >= d {
        q = q.wrapping_add(1);
        rem -= d;
    }
    (q, rem)
}

/// Bring down one limb and divide by a divisor of the given length, whose
/// top bit is set. The remainder must be below the divisor. Limbs above the
/// length are zero in both.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 1 <= len <= N, d[len-1] >= 9223372036854775808,
        forall|i: int| len <= i < N ==> d[i] == 0,
        value(rem,len as int) < value(*d,len as int),
        len == 1 ==> inverts(d[0] as int,v as int,base()*base()),
        len > 1 ==> inverts(d[len-1]*base()+d[len-2],v as int,base()*base()*base()),
    ensures value(rem,len as int)*base()+next == z.0*value(*d,len as int)+value(z.1,len as int),
        value(z.1,len as int) < value(*d,len as int),
        forall|i: int| len <= i < N ==> z.1[i] == 0,
))]
pub(crate) const fn digit<const N: usize>(
    rem: [u64; N],
    next: u64,
    d: &[u64; N],
    v: u64,
    len: usize,
) -> (u64, [u64; N]) {
    if len == 1 {
        #[cfg(verus_keep_ghost)]
        proof! { math::single(rem); math::single(*d); }
        let (q, r) = two_by_one(rem[0], next, d[0], v);
        #[cfg(verus_keep_ghost)]
        proof! { assert forall|a: [u64; N]| value(a,1) == a[0] by { math::single(a); } }
        return (q, word(r));
    }
    let top = (d[len - 1] as u128) << 64 | d[len - 2] as u128;
    let u = (rem[len - 1] as u128) << 64 | rem[len - 2] as u128;
    let third = if len > 2 { rem[len - 3] } else { next };
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost k = len-2;
        math::join(d[len-1],d[len-2]);
        math::join(rem[len-1],rem[len-2]);
        math::leading(rem,len as int);
        math::leading(*d,len as int);
        math::dividend(rem,next,len as int);
        math::bounded(rem,k);
        math::bounded(*d,k);
        math::leading_bound(value(rem,k),u as int,value(*d,k),top as int,weight(k));
    }
    // Equal leading limbs select the largest digit.
    let (mut q, r, over) = if u < top {
        let (q, r) = three_by_two(u, third, top, v);
        (q, r, false)
    } else {
        // Here (u, third) - q × top = third + top.
        let (r, over) = top.overflowing_add(third as u128);
        (u64::MAX, r, over)
    };
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost full = r+bit(over)*(base()*base());
        if u >= top {
            assert(q*top == base()*top-top) by(nonlinear_arith) requires q == base()-1;
        }
        assert(u*base()+third == q*top+full);
    }
    // Subtract the digit times the lower limbs.
    let (mut z, mut borrow, mut i) = ([0; N], 0u64, 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant 2 <= len <= N, k == len-2, i <= k,
            brought(rem,next,i as int)-q*value(*d,i as int) == value(z,i as int)-borrow*weight(i as int),
            forall|j: int| i <= j < N ==> z[j] == 0,
        decreases len-i,
    ))]
    while i + 2 < len {
        let limb = if i == 0 { next } else { rem[i - 1] };
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost (old, from) = (z, borrow);
            math::digit_column(q as int,d[i as int] as int,borrow as int);
        }
        let t = q as u128 * d[i] as u128 + borrow as u128;
        #[cfg(verus_keep_ghost)]
        proof! { math::halves(t); }
        let (x, b) = limb.overflowing_sub(t as u64);
        z[i] = x;
        borrow = (t >> 64) as u64 + b as u64;
        #[cfg(verus_keep_ghost)]
        proof! {
            math::frame(old,z,i as int);
            math::bring(rem,next,i as int);
            math::lower(brought(rem,next,i as int),value(*d,i as int),value(z,i as int),limb as int,
                q as int,d[i as int] as int,x as int,from as int,borrow as int,weight(i as int));
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost low_part = z;
        math::bounded(z,k);
        math::combine(brought(rem,next,k),u*base()+third,q as int,full,top as int,value(*d,k),value(z,k),
            borrow as int,weight(k));
        math::residual_sign(value(z,k),full,borrow as int,value(*d,k),top as int,weight(k));
        let ghost n = value(rem,len as int)*base()+next;
        let ghost dv = value(*d,len as int);
        math::bounded(*d,len as int);
        math::proper(n,value(rem,len as int),next as int,dv,q as int,full < top);
        assert(n-q*dv == value(z,k)+(full-borrow)*weight(k));
        if full >= borrow { math::leading_fits(value(z,k),full-borrow,weight(k),base()*base()); }
    }
    let (r, low) = r.overflowing_sub(borrow as u128);
    #[cfg(verus_keep_ghost)]
    proof! { math::halves(r); }
    z[len - 2] = r as u64;
    z[len - 1] = (r >> 64) as u64;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        math::frame(low_part,z,k);
        math::leading(z,len as int);
        let ghost before = z;
        math::shifted_back(value(z,k),full-borrow,r as int,weight(k),full < borrow);
    }
    if low && !over {
        // The leading two limbs overestimate the digit by one.
        #[cfg(verus_keep_ghost)]
        proof! { math::nonzero_digit(n,q as int,dv); }
        q -= 1;
        z = add(z, *d, false).0;
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost sum = z;
            math::restored(before,*d,z,len as int);
            assert(n-(q+1)*dv == n-q*dv-dv) by(nonlinear_arith);
        }
        if len < N {
            // The carry cancels the borrow.
            z[len] = 0;
        }
        #[cfg(verus_keep_ghost)]
        proof! { math::frame(sum,z,len as int); }
    }
    (q, z)
}

/// The Verus proofs assume these specifications of the standard library.
#[cfg(kani)]
mod proofs {
    /// Split into halves, so that no sum below can wrap.
    const fn halves(x: u128) -> (u128, u128) {
        (x >> 64, x & 0xffff_ffff_ffff_ffff)
    }

    /// Check x + y = z + wrapped × 2^128 by columns.
    fn check(x: u128, y: u128, z: u128, wrapped: bool) {
        let ((x1, x0), (y1, y0), (z1, z0)) = (halves(x), halves(y), halves(z));
        let (carry, low) = halves(x0 + y0);
        assert!(low == z0 && x1 + y1 + carry == z1 + ((wrapped as u128) << 64));
    }

    #[kani::proof]
    fn wrapped_words() {
        let (x, y): (u64, u64) = (kani::any(), kani::any());
        let (z, c) = x.overflowing_add(y);
        assert!(x as u128 + y as u128 == z as u128 + ((c as u128) << 64));
        let (z, c) = x.overflowing_sub(y);
        assert!(x as u128 + ((c as u128) << 64) == z as u128 + y as u128);
    }

    /// Long division rounds a bit length up to whole limbs.
    #[kani::proof]
    fn rounded_up() {
        let x: u32 = kani::any();
        assert!(u64::from(x.div_ceil(64)) == (u64::from(x) + 63) / 64);
    }

    /// Scaling multiplies by powers of ten that fit a word.
    #[kani::proof]
    #[kani::unwind(21)]
    fn powers_of_ten() {
        let n: u32 = kani::any();
        kani::assume(n <= 19);
        let (mut z, mut i) = (1u128, 0);
        while i < n {
            z *= 10;
            i += 1;
        }
        assert!(u128::from(10u64.pow(n)) == z);
    }

    #[kani::proof]
    fn wrapped_pairs() {
        let (x, y): (u128, u128) = (kani::any(), kani::any());
        let (z, c) = x.overflowing_add(y);
        check(x, y, z, c);
        // The difference satisfies z + y = x + borrow × 2^128.
        let (z, c) = x.overflowing_sub(y);
        check(z, y, x, c);
    }
}
