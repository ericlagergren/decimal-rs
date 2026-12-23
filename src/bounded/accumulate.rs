//! Exact arithmetic on aligned coefficients.
#[cfg(verus_keep_ghost)]
use vstd::array::ArrayAdditionalSpecFns;
#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecAdd, SpecMul, SpecOrd, SpecSub, int, proof, proof_decl, verus_spec};

#[cfg(verus_keep_ghost)]
use crate::{
    accumulate_math::{advance, base, finish, inv, op},
    limb_math::high,
};

/// Compute a*d + b or a*d - b - borrow in base 2^64. Subtraction
/// complements b and injects the low carry unless a unit is borrowed.
#[inline]
#[expect(
    clippy::indexing_slicing,
    reason = "the verified loop visits exactly the eight limbs"
)]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires borrow ==> sub, 0 <= op(high(a,0),d as int,high(b,0),sub,borrow) < base(8),
    ensures high(z,0) == op(high(a,0),d as int,high(b,0),sub,borrow),
))]
pub(super) const fn combine(a: [u64; 8], d: u64, b: [u64; 8], sub: bool, borrow: bool) -> [u64; 8] {
    let mut q = [0u64; 8];
    let mut carry = (sub && !borrow) as u64;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= 8, inv(a,d,b,sub,borrow,q,carry,i as int),
        decreases 8 - i,
    ))]
    while i < 8 {
        let y = if sub { u64::MAX - b[i] } else { b[i] };
        #[cfg(verus_keep_ghost)]
        proof! { crate::accumulate_math::product_bound(a[i as int],d); }
        let t = a[i] as u128 * d as u128 + y as u128 + carry as u128;
        let radix = 18_446_744_073_709_551_616u128;
        let next = (t / radix) as u64;
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost prev = q; }
        q[i] = (t % radix) as u64;
        #[cfg(verus_keep_ghost)]
        proof! {
            vstd::arithmetic::div_mod::lemma_fundamental_div_mod(t as int,radix as int);
            advance(a,d,b,sub,borrow,prev,carry,i as int,q,next);
        }
        carry = next;
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { finish(a,d,b,sub,borrow,q,carry); }
    q
}

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::power::pow,
    prelude::{SpecEuclideanOrRealDiv, nat},
};

use super::limbs;

/// Multiply two compact coefficients exactly, using both halves of b.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures high(z,0) == a as int*b, 0 <= high(z,0) < pow(10,78),
))]
#[inline]
pub(super) const fn product(a: u128, b: u128) -> [u64; 8] {
    let radix = 18_446_744_073_709_551_616u128;
    let lo = (b % radix) as u64;
    let hi = (b / radix) as u64;
    let words = limbs::expand(a);
    #[cfg(verus_keep_ghost)]
    proof! {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(b as int,radix as int);
        crate::accumulate_math::capacity();
        crate::accumulate_math::product(a as int,b as int,lo as int,hi as int);
        reveal_with_fuel(high,9);
    }
    let upper = combine(words, hi, [0; 8], false, false);
    let [x, y, z, _, _, _, _, _] = upper;
    combine(words, lo, [0, x, y, z, 0, 0, 0, 0], false, false)
}

/// Append decimal zeros in blocks with a single-word multiplier.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires high(a,0)*pow(10,n as nat) < pow(10,124),
    ensures high(z,0) == high(a,0)*pow(10,n as nat),
))]
pub(super) const fn scale(a: [u64; 8], n: u32) -> [u64; 8] {
    let mut q = a;
    let mut left = n;
    #[cfg(verus_keep_ghost)]
    proof! {
        crate::limb_math::bounds(a);
        vstd::arithmetic::power::lemma_pow0(10);
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant left <= n, high(q,0) == high(a,0)*pow(10,(n-left) as nat),
            0 <= high(a,0), high(a,0)*pow(10,n as nat) < pow(10,124),
        decreases left,
    ))]
    while left > 0 {
        let k = if left < 19 { left } else { 19 };
        let d = crate::midpoint::power_of_ten(k);
        #[cfg(verus_keep_ghost)]
        proof! {
            crate::limb_math::divisor(k as nat);
            crate::accumulate_math::grow(high(a,0),n as nat,k as nat,(n-left) as nat);
            reveal_with_fuel(high,9);
        }
        q = combine(q, d as u64, [0; 8], false, false);
        left -= k;
    }
    q
}

/// Compare from the high end so the first unequal limb decides.
#[inline]
#[expect(
    clippy::indexing_slicing,
    reason = "each index follows a decrement from at most eight"
)]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures z == (high(a,0) > high(b,0)),
))]
pub(super) const fn greater(a: [u64; 8], b: [u64; 8]) -> bool {
    let mut i = 8usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= 8, high(a,i as int) == high(b,i as int),
        decreases i,
    ))]
    while i > 0 {
        i -= 1;
        if a[i] != b[i] {
            #[cfg(verus_keep_ghost)]
            proof! { crate::accumulate_math::order(a,b,i as int); }
            return a[i] > b[i];
        }
    }
    false
}
