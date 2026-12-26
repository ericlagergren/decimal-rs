//! Long division for decimal shifts of a 512-bit coefficient.

use core::cmp::Ordering;

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::div_mod::{lemma_fundamental_div_mod, lemma_multiply_divide_lt},
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecSub, int, nat, proof, proof_decl,
        verus_spec,
    },
};

#[cfg(verus_keep_ghost)]
use crate::limb_math::{self, append, high, unchanged};
use crate::midpoint;

/// One past the largest limb.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
const RADIX: u128 = 18_446_744_073_709_551_616;

/// Append one base-2^64 digit to a proper remainder. The quotient
/// therefore fits in one limb and the dividend fits in two.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires carry < d,
    ensures z.1 < d,
        carry as int * 18446744073709551616 + word == z.0 as int * d + z.1,
))]
const fn step(word: u64, carry: u64, d: u64) -> (u64, u64) {
    if carry == 0 && word < d {
        return (0, word);
    }
    let pair = (carry as u128) * RADIX + word as u128;
    let d = d as u128;
    #[cfg(verus_keep_ghost)]
    proof! {
        lemma_multiply_divide_lt(pair as int, d as int, 18446744073709551616);
        lemma_fundamental_div_mod(pair as int, d as int);
        vstd::arithmetic::mul::lemma_mul_is_commutative(d as int, (pair as int)/(d as int));
    }
    ((pair / d) as u64, (pair % d) as u64)
}

/// Divide all eight limbs by one positive limb, most significant first.
#[expect(
    clippy::indexing_slicing,
    reason = "the loop decrements from eight before each access"
)]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires d > 0,
    ensures z.1 < d, high(a, 0) == high(z.0, 0) * d + z.1,
))]
#[inline(always)]
pub(super) const fn divide(a: [u64; 8], d: u64) -> ([u64; 8], u64) {
    let mut q = [0u64; 8];
    let mut r = 0u64;
    let mut i = 8usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= 8, r < d, high(a, i as int) == high(q, i as int) * d + r,
        decreases i,
    ))]
    while i > 0 {
        i -= 1;
        let (digit, rem) = step(a[i], r, d);
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost prev = q;
            append(high(a, i+1), high(q, i+1), r as int, d as int, a[i as int] as int, digit as int, rem as int);
        }
        q[i] = digit;
        #[cfg(verus_keep_ghost)]
        proof! { unchanged(prev, q, i+1); }
        r = rem;
    }
    (q, r)
}

/// Drop up to 19 digits per pass. Only the final remainder determines
/// the side of half, with all previous remainders folded into the tail.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 1 <= n <= 154,
    ensures limb_math::cut(high(a, 0), tail, n as nat, high(z.0, 0), z.1, z.2),
))]
const fn cut_wide(a: [u64; 8], n: u32, tail: bool) -> ([u64; 8], bool, Ordering) {
    let mut m = a;
    let mut left = n;
    let mut sticky = tail;
    #[cfg(verus_keep_ghost)]
    proof! { limb_math::identity(high(a,0),tail); }
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            1 <= left <= n,
            limb_math::prefix(high(a, 0), tail, (n-left) as nat, high(m, 0), sticky),
        decreases left,
    ))]
    loop {
        let k = if left < 19 { left } else { 19 };
        #[cfg(verus_keep_ghost)]
        proof! { limb_math::divisor(k as nat); }
        let d = midpoint::power_of_ten(k) as u64;
        // Automatic scale selection commonly removes one to three places.
        // Expose those divisors as constants to the limb loop.
        let (q, r) = match d {
            10 => divide(m, 10),
            100 => divide(m, 100),
            1000 => divide(m, 1000),
            _ => divide(m, d),
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            limb_math::extend(high(a, 0), tail, (n-left) as nat, k as nat, high(q, 0), r as int, sticky);
        }
        if k == left {
            let half = midpoint::compare_half(r as u128, d as u128);
            let (lost, side) = midpoint::with_tail(r != 0, half, sticky);
            return (q, lost, side);
        }
        m = q;
        sticky |= r != 0;
        left -= k;
    }
}

/// Return the low two limbs, even when the coefficient is larger.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures high(a, 0) <= u128::MAX ==> z == high(a, 0),
))]
pub(super) const fn low(a: [u64; 8]) -> u128 {
    let [lo, hi, _, _, _, _, _, _] = a;
    #[cfg(verus_keep_ghost)]
    proof! { limb_math::bounds(a); }
    (hi as u128) * RADIX + lo as u128
}

/// Narrow only when the quotient fits, before attempting any increment.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures z == if high(a, 0) > u128::MAX { None } else { Some(high(a, 0) as u128) },
))]
pub(super) const fn narrow(a: [u64; 8]) -> Option<u128> {
    let [_, _, c, d, e, f, g, h] = a;
    #[cfg(verus_keep_ghost)]
    proof! { limb_math::bounds(a); }
    if c == 0 && d == 0 && e == 0 && f == 0 && g == 0 && h == 0 {
        Some(low(a))
    } else {
        None
    }
}

/// Expand a compact quotient into the low two limbs.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(a => ensures high(a, 0) == q))]
pub(super) const fn expand(q: u128) -> [u64; 8] {
    let base = RADIX;
    let a = [(q % base) as u64, (q / base) as u64, 0, 0, 0, 0, 0, 0];
    #[cfg(verus_keep_ghost)]
    proof! {
        lemma_fundamental_div_mod(q as int, base as int);
        limb_math::bounds(a);
    }
    a
}

/// A nonpositive shift passes through the tail with a placeholder
/// midpoint. Rounding a tail requires a positive shift.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures
        n >= 0 ==> limb_math::cut(high(a, 0), tail, n as nat, high(z.0, 0), z.1, z.2),
        n <= 0 ==> z == (a, tail, Ordering::Less),
))]
pub(super) const fn cut(a: [u64; 8], n: i64, tail: bool) -> ([u64; 8], bool, Ordering) {
    #[cfg(verus_keep_ghost)]
    proof! { limb_math::bounds(a); }
    if n <= 0 {
        #[cfg(verus_keep_ghost)]
        proof! { limb_math::identity(high(a,0),tail); }
        return (a, tail, Ordering::Less);
    }
    // The largest coefficient is strictly below half of 10^155.
    if n > 154 {
        #[cfg(verus_keep_ghost)]
        proof! { limb_math::beyond(a, n as nat); }
        return (
            expand(0),
            tail || !matches!(narrow(a), Some(0)),
            Ordering::Less,
        );
    }
    if let (true, Some(m)) = (n <= 38, narrow(a)) {
        #[cfg(verus_keep_ghost)]
        proof! { limb_math::divisor(n as nat); }
        let d = midpoint::power_of_ten(n as u32);
        let (q, lost, side) = midpoint::cut_compact(m, d, tail);
        return (expand(q), lost, side);
    }
    cut_wide(a, n as u32, tail)
}
