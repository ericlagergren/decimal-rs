//! Decimal quotient generation for compact operands.
#[cfg(verus_keep_ghost)]
use vstd::{
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecSub, int, nat,
        proof, proof_decl, verus_spec,
    },
};

use super::{Decoded, Value, Wide, accumulate, digits, limbs};
use crate::{ConversionError, Rounding};
#[cfg(verus_keep_ghost)]
use crate::{
    limb_math::{high, unchanged},
    quotient_math as math,
};

/// Append one word to the remainder. Estimate the digit from the high
/// limb of the normalized divisor and correct it using the low limb.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires v > u64::MAX, carry as int + s <= v, 0 < s <= u64::MAX,
    ensures z.1 < v, carry as int * 18446744073709551616 + word as int*s == z.0 as int*v + z.1,
))]
const fn step(carry: u128, word: u64, v: u128, s: u128) -> (u64, u128) {
    let b = 18_446_744_073_709_551_616u128;
    #[cfg(verus_keep_ghost)]
    proof! { math::normalize(carry as int,word as int,v as int,s as int); }
    let scaled = word as u128 * s;
    let n = carry + scaled / b;
    let l = scaled % b;
    let hi = v / b;
    let lo = v % b;
    let guess = n / hi;
    let mut q = if guess < b { guess } else { b - 1 };
    #[cfg(verus_keep_ghost)]
    proof! { math::start(n as int,l as int,v as int,q as int); }
    let mut h = n - q * hi;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            n as int*b+l == carry as int*b+word as int*s,
            q < b, b == 18446744073709551616, b <= v, hi == v as int/(b as int),
            lo == v as int%(b as int), l < b,
            math::estimate(n as int,l as int,v as int,q as int,h as int),
        decreases q,
    ))]
    loop {
        #[cfg(verus_keep_ghost)]
        proof! { math::residual(n as int,l as int,v as int,q as int,h as int); }
        let correction = q * lo;
        if h >= b || h * b + l >= correction {
            // The residual is below v, even if the subtraction's
            // left operand needs a 129th bit.
            #[cfg(verus_keep_ghost)]
            proof! { assert(h < 2*b); }
            let top = if h >= b { h - b } else { h };
            let r = (top * b + l).wrapping_sub(correction);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(r as int == h as int*b+l-correction);
            }
            return (q as u64, r);
        }
        #[cfg(verus_keep_ghost)]
        proof! { math::reduce(n as int,l as int,v as int,q as int,h as int); }
        q -= 1;
        h += hi;
    }
}

/// Divide a scaled coefficient by the original, nonzero denominator.
#[expect(
    clippy::indexing_slicing,
    reason = "the loop counts down from eight before each access"
)]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires d > 0,
    ensures z.1 < d, high(a,0) == high(z.0,0)*d+z.1,
))]
const fn divide(a: [u64; 8], d: u128) -> ([u64; 8], u128) {
    if d <= u64::MAX as u128 {
        let (q, r) = limbs::divide(a, d as u64);
        return (q, r as u128);
    }
    // The largest fitting multiple of d has its top bit set.
    let s = u128::MAX / d;
    #[cfg(verus_keep_ghost)]
    proof! { math::factor(d as int); }
    // Keep the remainder normalized across the entire loop.
    let v = d * s;
    let mut q = [0u64; 8];
    let mut r = 0u128;
    let mut i = 8usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= 8, r < v, d > u64::MAX, 0 < s <= u64::MAX,
            v == d as int*s, v > u64::MAX,
            high(a,i as int)*s == high(q,i as int)*v + r,
        decreases i,
    ))]
    while i > 0 {
        i -= 1;
        #[cfg(verus_keep_ghost)]
        proof! {
            math::unscale(high(a,i+1),d as int,s as int,high(q,i+1),r as int);
            math::normalize(0,a[i as int] as int,v as int,s as int);
            vstd::arithmetic::mul::lemma_mul_strict_inequality(a[i as int] as int,d as int,s as int);
        }
        let (digit, rem) = if r == 0 {
            (0, a[i] as u128 * s)
        } else {
            step(r, a[i], v, s)
        };
        #[cfg(verus_keep_ghost)]
        proof_decl! {
            let ghost prev = q;
            math::append(high(a,i+1),high(q,i+1),r as int,v as int,s as int,
                a[i as int] as int,digit as int,rem as int);
        }
        q[i] = digit;
        #[cfg(verus_keep_ghost)]
        proof! { unchanged(prev,q,i+1); }
        r = rem;
    }
    #[cfg(verus_keep_ghost)]
    proof! { math::unscale(high(a,0),d as int,s as int,high(q,0),r as int); }
    (q, r / s)
}

#[cfg(verus_keep_ghost)]
use vstd::arithmetic::power::pow;

/// Keep the u128 fast path when the scaled numerator fits.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires d > 0, k <= 123, a as int*pow(10,k as nat) < pow(10,124),
    ensures ({
        let m = a as int*pow(10,k as nat);
        high(z.0,0) == m/(d as int) && z.1 == m%(d as int) && z.1 < d
    }),
))]
const fn scaled_div(a: u128, d: u128, k: u32) -> ([u64; 8], u128) {
    if k <= 38 {
        let scale = crate::midpoint::power_of_ten(k);
        if let Some(m) = a.checked_mul(scale) {
            return (limbs::expand(m / d), m % d);
        }
    }
    // Near the 39-digit guard budget the shift is usually 39 or 40.
    // Form the first 38 places as one compact product, then append the
    // remaining digits with a single word multiply.
    let m = if matches!(k, 38..=57) {
        let t = accumulate::product(a, crate::midpoint::power_of_ten(38));
        let f = crate::midpoint::power_of_ten(k - 38);
        #[cfg(verus_keep_ghost)]
        proof! {
            if k == 38 { vstd::arithmetic::power::lemma_pow0(10); }
            else { crate::limb_math::divisor((k-38) as nat); }
            crate::accumulate_math::grow(a as int,k as nat,(k-38) as nat,38);
            reveal_with_fuel(high,9);
        }
        accumulate::combine(t, f as u64, [0; 8], false, false)
    } else {
        accumulate::scale(limbs::expand(a), k)
    };
    let (q, r) = divide(m, d);
    #[cfg(verus_keep_ghost)]
    proof! {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(high(m,0),d as int,high(q,0),r as int);
    }
    (q, r)
}

/// Remove only trailing zeros introduced by the shift. Stop at the
/// preferred exponent or at the first nonzero remainder.
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures z.1 <= k, high(a,0) == high(z.0,0)*pow(10,z.1 as nat),
        z.1 < k ==> high(z.0,0)%10 != 0,
))]
const fn trim(a: [u64; 8], k: u32) -> ([u64; 8], u32) {
    let mut q = a;
    let mut n = 0u32;
    #[cfg(verus_keep_ghost)]
    proof! {vstd::arithmetic::power::lemma_pow0(10);}
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant n <= k, high(a,0) == high(q,0)*pow(10,n as nat),
        decreases k-n,
    ))]
    while n < k {
        #[cfg(verus_keep_ghost)]
        proof! { crate::limb_math::bounds(q); }
        let (x, r) = match limbs::narrow(q) {
            Some(m) => (limbs::expand(m / 10), (m % 10) as u64),
            None => limbs::divide(q, 10),
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            vstd::arithmetic::div_mod::lemma_fundamental_div_mod(high(q,0),10);
            vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(high(q,0),10,high(x,0),r as int);
        }
        if r != 0 {
            return (q, n);
        }
        #[cfg(verus_keep_ghost)]
        proof! { math::strip(high(q,0),high(x,0),n as nat); }
        q = x;
        n += 1;
    }
    (q, n)
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
impl Value {
    /// Divide at a known quantum. Keep the exact remainder until the only
    /// rounding decision, including for ties at the signed range boundary.
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires d > 0, k <= 77,
        ensures math::target(a as int,d as int,k as nat,neg,mode,z),
    ))]
    pub(crate) const fn quotient_at(
        a: u128,
        d: u128,
        k: u32,
        neg: bool,
        mode: Rounding,
    ) -> Result<u128, ConversionError> {
        #[cfg(verus_keep_ghost)]
        proof! { math::capacity(a as int,k as nat); }
        let (words, r) = scaled_div(a, d, k);
        #[cfg(verus_keep_ghost)]
        proof! { crate::limb_math::bounds(words); }
        let Some(q) = limbs::narrow(words) else {
            return Err(ConversionError::Range);
        };
        match crate::midpoint::round_parts(q, r, d, neg, mode) {
            Some(n) => Ok(n),
            None => Err(ConversionError::Range),
        }
    }

    /// Generate an explicit guard digit, preserving the preferred
    /// exponent of an exact quotient whenever possible.
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires crate::term_math::operand(a),crate::term_math::operand(b),
            a.coeff > 0,b.coeff > 0,1 <= precision <= 84,
        ensures crate::term_math::guarded(z,precision as nat),
            math::quotient(a,b,z),
    ))]
    pub(crate) const fn quotient(a: Decoded, b: Decoded, precision: i64) -> Self {
        // No shift or trailing-zero scan is needed at the preferred exponent.
        if a.coeff == b.coeff {
            #[cfg(verus_keep_ghost)]
            proof! {
                vstd::arithmetic::power::lemma_pow0(10);
                vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(a.coeff as int,b.coeff as int,1,0);
            }
            return Self {
                neg: a.neg ^ b.neg,
                m: Wide::from_limbs(limbs::expand(1)),
                e: a.exp - b.exp,
                tail: false,
            };
        }
        let da = digits(a.wide().m);
        let db = digits(b.wide().m);
        let gap = precision + 1 + db - da;
        let k = if gap > 0 { gap as u32 } else { 0 };
        #[cfg(verus_keep_ghost)]
        proof! { math::guard(a.coeff as int,b.coeff as int,da as int,db as int,precision as nat,k as nat); }
        let (q, remainder) = scaled_div(a.coeff, b.coeff, k);
        let tail = remainder != 0;
        let (words, removed) = if tail { (q, 0) } else { trim(q, k) };
        #[cfg(verus_keep_ghost)]
        proof! {
            math::finish(a.coeff as int,b.coeff as int,k as nat,high(q,0),tail,high(words,0),removed as nat);
        }
        Self {
            neg: a.neg ^ b.neg,
            m: Wide::from_limbs(words),
            e: a.exp - b.exp - (k - removed) as i64,
            tail,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Decoded, Value, Wide, divide, step};
    use crate::{ConversionError, Rounding, bounded::ten};

    /// This digit estimate is two high. The final subtraction crosses
    /// the u128 boundary before producing a proper remainder.
    #[test]
    fn correct_twice() {
        let d = 175569905297389388292811726081903229578;
        let carry = 165262099306193703133091845924049865775;
        let word = 4135309405365011888;
        assert_eq!(u128::MAX / d, 1);
        assert_eq!(
            step(carry, word, d, 1),
            (
                17363725553200819777,
                165878889805697112165897809572165590182
            )
        );
    }

    /// Compare the full quotient and remainder against a separate
    /// implementation, including both sides of the single-limb cutoff.
    #[test]
    fn long_division() {
        let b = 1u128 << 64;
        let mut state = 1u64;
        for _ in 0..512 {
            let words = core::array::from_fn(|_| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state
            });
            for d in [
                1,
                b - 1,
                b,
                b + 1,
                (1 << 127) - 1,
                1 << 127,
                u128::MAX,
                1 | ((state as u128) << 64) | state.reverse_bits() as u128,
            ] {
                let (q, r) = divide(words, d);
                let reference = Wide::from_limbs(words).div_rem(Wide::from(d));
                assert_eq!((Wide::from_limbs(q), Wide::from(r)), reference);
            }
        }
    }

    /// Include a repeating quotient that already exceeds u128 at an
    /// explicitly requested scale and exact zeros at the preferred quantum.
    #[test]
    fn guard_and_quantum() {
        let word = |m| Decoded::finite(false, m, 0);
        for p in [1, 7, 16, 30, 34, 39, 77, 84] {
            let v = Value::quotient(word(1200), word(3), p);
            assert_eq!((v.m, v.e, v.tail), (Wide::from(400), 0, false));
            let v = Value::quotient(word(1), word(8), p.max(3));
            assert_eq!((v.m, v.e, v.tail), (Wide::from(125), -3, false));
            let q = Value::quotient(word(1), word(u128::MAX), p);
            assert!(q.tail && q.m >= ten(p as usize));
            assert_eq!(q.m, ten((-q.e) as usize) / Wide::from(u128::MAX));
        }
        let v = Value::quotient(word(1), word(3), 39);
        let shifted = Value { e: 0, ..v };
        for mode in [None, Some(Rounding::Down), Some(Rounding::HalfEven)] {
            assert_eq!(shifted.scaled(0, mode), Err(ConversionError::Range));
        }
    }
}
