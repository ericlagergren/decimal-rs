//! Reciprocal parameters shared by interchange arithmetic and DPD packing.
//!
//! For M < d·10^p, d = 10^k, let a = floor(log2(d)), n = M >> a
//! and c = floor(2^(w+a)/d). Compute q = (n*c) >> w. Both truncations
//! round down. Before flooring n*c / 2^w the error is bounded by
//! 2^a/d + n/2^w < 2^a/d + 2·10^p/2^w < 1 (checked below).
//! Thus q is exact or one low and the residual is less than 2d. Only
//! the low word of M - q*d is needed to correct both q and the remainder.

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::power2::pow2,
    prelude::{
        SpecAdd, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, SpecShl, SpecShr, SpecSub, int, nat,
        proof, verus_spec,
    },
};

#[cfg(verus_keep_ghost)]
use crate::{narrow, newton, reciprocal_math as math, short_division as short};

/// Precomputed parameters for division by a decimal power.
#[derive(Clone, Copy)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct Reciprocal {
    /// 10^k.
    pub(super) divisor: u128,
    /// Floor of the binary logarithm of the divisor.
    pub(super) shift: usize,
    /// Floor of 2^(128+shift) / divisor. The high half gives the 64-bit multiplier.
    pub(super) multiplier: u128,
}

/// Long division at compile time. The remainder stays below 10^34.
const fn reciprocal(k: u32) -> Reciprocal {
    let divisor = 10u128.pow(k);
    let shift = divisor.ilog2() as usize;
    let mut rem = 1u128 << shift;
    let mut multiplier = 0u128;
    let mut i = 0;
    while i < 128 {
        rem *= 2;
        multiplier <<= 1;
        if rem >= divisor {
            rem -= divisor;
            multiplier += 1;
        }
        i += 1;
    }
    // Bound the first error term by 499/500 for every supported cut.
    assert!((1u128 << shift) * 500 <= divisor * 499);
    Reciprocal {
        divisor,
        shift,
        multiplier,
    }
}

/// A zero cut is exact and never uses a reciprocal. Keep its divisor
/// available for the digit count comparison at 10^34.
#[expect(
    clippy::indexing_slicing,
    reason = "table initialization is checked during const evaluation"
)]
const POWERS: [Reciprocal; 35] = {
    // The second error term is below 1/500 in both word sizes.
    assert!(2 * 10u64.pow(16) * 500 < u64::MAX);
    assert!(2 * 10u128.pow(34) * 500 < u128::MAX);
    let mut t = [Reciprocal {
        divisor: 1,
        shift: 0,
        multiplier: 0,
    }; 35];
    let mut k = 1;
    while k <= 34 {
        t[k] = reciprocal(k as u32);
        k += 1;
    }
    t
};

/// All table-backed shifts and input precisions are in 0..=34.
#[inline]
#[expect(
    clippy::indexing_slicing,
    reason = "product cuts are at most 34 and longer alignment shifts use pow"
)]
pub(super) const fn power(k: usize) -> Reciprocal {
    POWERS[k]
}

/// Split off k digits, 1 <= k <= 18, with a quotient below 10^16.
/// Both the shifted dividend and the residual fit in 64 bits.
#[inline]
pub(super) const fn split(m: u128, k: usize) -> (u64, u64) {
    split64(m, power(k))
}

/// Divide using the high half of the table multiplier.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires t.shift < 128,
        math::valid(t.divisor as int, pow2(t.shift as nat) as int,
                    t.multiplier as int/math::word(), math::word()),
        m < t.divisor as int * 10000000000000000,
    ensures z.1 < t.divisor, m == z.0 as int*t.divisor + z.1,
))]
pub(super) const fn split64(m: u128, t: Reciprocal) -> (u64, u64) {
    let d = t.divisor as u64;
    #[cfg(verus_keep_ghost)]
    proof! {
        math::shifted(m as int,d as int,pow2(t.shift as nat) as int,10000000000000000,math::word());
        math::shift(m,t.shift);
        math::high(t.multiplier);
    }
    let n = m >> t.shift;
    let c = t.multiplier >> 64;
    #[cfg(verus_keep_ghost)]
    proof! { math::product(n as int,c as int); }
    let product = n * c;
    let q = (product >> 64) as u64;
    #[cfg(verus_keep_ghost)]
    proof! {
        math::high(product);
        math::estimate(m as int,d as int,pow2(t.shift as nat) as int,math::word(),
                       c as int,n as int,q as int);
        math::residual(m as int,q as int*d,math::word());
    }
    let r = ((m % 18_446_744_073_709_551_616) as u64).wrapping_sub(q.wrapping_mul(d));
    #[cfg(verus_keep_ghost)]
    proof! { math::correct(m as int,d as int,q as int,r as int); }
    if r >= d { (q + 1, r - d) } else { (q, r) }
}

/// Multiply two words into a low and high pair. Each middle column
/// accumulates just one cross product before propagating its carry.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures a as int*b == z.0 + z.1*math::double(),
        z.1 == (a as int*b)/math::double(),
))]
const fn full_mul(a: u128, b: u128) -> (u128, u128) {
    let w = 18_446_744_073_709_551_616u128;
    let (al, ah) = (a % w, a / w);
    let (bl, bh) = (b % w, b / w);
    #[cfg(verus_keep_ghost)]
    proof! {
        math::product(al as int,bl as int);
        math::product(ah as int,bl as int);
        math::product(al as int,bh as int);
        math::product(ah as int,bh as int);
    }
    let ll = al * bl;
    let mid1 = ah * bl + ll / w;
    let mid2 = al * bh + mid1 % w;
    let hi = ah * bh + mid1 / w + mid2 / w;
    let lo = ll % w + (mid2 % w) * w;
    #[cfg(verus_keep_ghost)]
    proof! {
        math::columns(a as int,b as int,ll as int,mid1 as int,mid2 as int);
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(
            a as int*b, math::double(), hi as int, lo as int);
    }
    (lo, hi)
}

/// Shift a full product right by 108 bits.
/// The caller establishes that the shifted value fits in one word.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires (hi*math::double()+lo)/newton::x() < math::double(),
    ensures z == (hi*math::double()+lo)/newton::x(),
))]
const fn shift108(lo: u128, hi: u128) -> u128 {
    #[cfg(verus_keep_ghost)]
    proof! {
        reveal(vstd::arithmetic::power::pow);
        assert(pow2(108) == newton::x()) by(compute_only);
        math::join(lo,hi,108);
    }
    (lo >> 108) + (hi << 20)
}

/// Approximate 2^172/b from below using one native 64-bit division.
/// Round b up at bit 80, then refine the 2^143 estimate. Dropping
/// 52 low bits before the product keeps the correction within u128.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires newton::input(b as int),
    ensures z < 9223372036854775808,
        0 <= newton::scale()-z as int*b < newton::seed_bound(),
))]
const fn narrow_seed(b: u128) -> u128 {
    #[cfg(verus_keep_ghost)]
    proof! {
        math::shift((b-1) as u128,80);
        reveal(vstd::arithmetic::power::pow);
        assert(pow2(80) == narrow::unit()) by(compute_only);
        assert(1u64 << 63 == 9223372036854775808u64) by(bit_vector);
    }
    let high = ((b - 1) >> 80) as u64 + 1;
    let s = ((1u64 << 63) / high) as u128;
    #[cfg(verus_keep_ghost)]
    proof! {
        narrow::first(b as int, high as int, s as int);
        math::residual(narrow::initial(),s as int*b,math::double());
    }
    // The residual fits in one low word because the seed is biased low.
    let residual = 0u128.wrapping_sub(s.wrapping_mul(b));
    #[cfg(verus_keep_ghost)]
    proof! {
        math::shift(residual,52);
        reveal(vstd::arithmetic::power::pow);
        assert(pow2(52) == narrow::split()) by(compute_only);
        narrow::product(s as int,residual as int);
    }
    let product = s * (residual >> 52);
    #[cfg(verus_keep_ghost)]
    proof! {
        math::shift(product,62);
        reveal(vstd::arithmetic::power::pow);
        assert(pow2(62) == narrow::divisor()) by(compute_only);
        narrow::finish(b as int,s as int,residual as int,(product >> 62) as int);
    }
    s * 536_870_912 + (product >> 62)
}

/// Divide two 34-digit coefficients. Their ratio lies strictly between
/// 0.1 and 10, so one comparison chooses the decimal shift. For the
/// scaled dividend m we have 10^33 <= m/b < 10^34.
///
/// Round the divisor up before computing a low estimate of 2^172/b.
/// One Newton step produces a low estimate of 2^236/b. Truncating m
/// and using this reciprocal each cost less than half a quotient unit.
/// The integer quotient is therefore exact or one low.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires newton::input(a as int), newton::input(b as int),
    ensures z.2 == (if a < b {34usize} else {33usize}),
        newton::input(z.0 as int), z.1 < b,
        a as int * vstd::arithmetic::power::pow(10,z.2 as nat) == z.0 as int*b + z.1,
))]
pub(super) const fn full_division(a: u128, b: u128, narrow: bool) -> (u128, u128, usize) {
    let factors = &[
        1_000_000_000_000_000_000_000_000_000_000_000u128,
        10_000_000_000_000_000_000_000_000_000_000_000u128,
    ];
    let i = (a < b) as usize;
    let k = 33 + i;
    #[expect(clippy::indexing_slicing, reason = "a boolean index is zero or one")]
    let factor = factors[i];
    let seed = if narrow {
        narrow_seed(b)
    } else {
        #[cfg(verus_keep_ghost)]
        proof! {
            math::shift((b-1) as u128,50);
            reveal(vstd::arithmetic::power::pow);
            assert(pow2(50) == 1125899906842624nat) by(compute_only);
            assert(1u128 << 122 == 5316911983139663491615228241121378304u128) by(bit_vector);
        }
        let high = ((b - 1) >> 50) + 1;
        let estimate = (1u128 << 122) / high;
        #[cfg(verus_keep_ghost)]
        proof! { newton::seed_error(b as int,high as int,estimate as int); }
        estimate
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(
            newton::scale(),math::double(),17592186044416,0);
        math::residual(newton::scale(),seed as int*b,math::double());
    }
    // 2^172 is a multiple of the word size and the error fits in u128.
    let residual = 0u128.wrapping_sub(seed.wrapping_mul(b));
    #[cfg(verus_keep_ghost)]
    proof! {
        newton::refine(b as int,seed as int,residual as int);
        newton::normalize(a as int,b as int,k,factor as int);
    }
    let (cl, ch) = full_mul(seed, residual);
    let correction = shift108(cl, ch);
    let reciprocal = seed * 18_446_744_073_709_551_616 + correction;
    let (lo, hi) = full_mul(a, factor);
    let n = shift108(lo, hi);
    let (_, q) = full_mul(n, reciprocal);
    #[cfg(verus_keep_ghost)]
    proof! {
        let m = hi*math::double()+lo;
        newton::estimate(m,b as int,n as int,reciprocal as int,q as int);
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(
            m, math::double(), hi as int, lo as int);
        math::residual(m,q as int*b,math::double());
    }
    // The exact residual is below 2b, which also fits in one word.
    let r = lo.wrapping_sub(q.wrapping_mul(b));
    #[cfg(verus_keep_ghost)]
    proof! {
        math::correct(hi*math::double()+lo,b as int,q as int,r as int);
        newton::digits(hi*math::double()+lo,b as int,q as int,r as int);
    }
    if r >= b { (q + 1, r - b, k) } else { (q, r, k) }
}

/// Divide the two halves of a product. Right shifting the full
/// dividend leaves at most 2*10^34 units, which fit in one word.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < t.shift < 128,
        math::valid(t.divisor as int, pow2(t.shift as nat) as int,
                    t.multiplier as int, math::double()),
        hi*math::double()+lo < t.divisor as int * 10000000000000000000000000000000000int,
    ensures z.1 < t.divisor, hi*math::double()+lo == z.0 as int*t.divisor + z.1,
))]
const fn split128(lo: u128, hi: u128, t: Reciprocal) -> (u128, u128) {
    let d = t.divisor;
    #[cfg(verus_keep_ghost)]
    proof! {
        math::shifted(hi*math::double()+lo,d as int,pow2(t.shift as nat) as int,
                      10000000000000000000000000000000000int,math::double());
        math::join(lo,hi,t.shift);
    }
    // The cuts at 33 and 34 decimal places use 109 and 112 bits.
    // Shift by the common 109 bits first. The remaining three bits
    // fit within the single resulting word.
    let n = if t.shift == 109 || t.shift == 112 {
        #[cfg(verus_keep_ghost)]
        proof! { math::full_shift(lo,hi,t.shift); }
        let high = (lo >> 109) + (hi << 19);
        if t.shift == 112 {
            #[cfg(verus_keep_ghost)]
            proof! { math::shift(high,3); }
            high >> 3
        } else {
            high
        }
    } else {
        (lo >> t.shift) + (hi << (128 - t.shift))
    };
    let (_, q) = full_mul(n, t.multiplier);
    #[cfg(verus_keep_ghost)]
    proof! {
        let m = hi*math::double()+lo;
        math::estimate(m,d as int,pow2(t.shift as nat) as int,math::double(),
                       t.multiplier as int,n as int,q as int);
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod_converse(
            m, math::double(), hi as int, lo as int);
        math::residual(m,q as int*d,math::double());
    }
    let r = lo.wrapping_sub(q.wrapping_mul(d));
    #[cfg(verus_keep_ghost)]
    proof! { math::correct(hi*math::double()+lo,d as int,q as int,r as int); }
    if r >= d { (q + 1, r - d) } else { (q, r) }
}

/// Reconstruct the dividend from the same four limbs.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < t.shift < 128,
        math::valid(t.divisor as int, pow2(t.shift as nat) as int,
                    t.multiplier as int, math::double()),
        math::value(m) < t.divisor as int * 10000000000000000000000000000000000int,
    ensures z.1 < t.divisor, math::value(m) == z.0 as int*t.divisor + z.1,
))]
pub(super) const fn split_words(m: [u64; 4], t: Reciprocal) -> (u128, u128) {
    let [a, b, c, d] = m;
    let w = 18_446_744_073_709_551_616u128;
    let lo = a as u128 + (b as u128) * w;
    let hi = c as u128 + (d as u128) * w;
    split128(lo, hi, t)
}

/// Certify each reciprocal against the defining inequalities, independently
/// of the long division that generated it. The 128-bit product c*d must
/// reach (x,0) exactly or fall short by a positive amount smaller than d.
#[cfg(test)]
const _: () = {
    assert!(power(0).divisor == 1);
    let mut k = 1;
    while k <= 34 {
        let t = power(k);
        let d = t.divisor;
        assert!(d == power(k - 1).divisor * 10);
        assert!(t.shift > 0 && t.shift < 128);
        let x = 1u128 << t.shift;
        assert!(d < 2 * x && x * 500 <= d * 499);
        assert!(d <= u128::MAX / 2);
        let (lo, hi) = full_mul(t.multiplier, d);
        assert!((hi == x && lo == 0) || (hi == x - 1 && lo != 0 && lo.wrapping_neg() < d));
        if k <= 18 {
            assert!(d * 2 <= u64::MAX as u128);
            let product = (t.multiplier >> 64) * d;
            assert!(product <= x << 64 && (x << 64) - product < d);
        }
        k += 1;
    }
};

/// Scale both operands to 34 digits. Cancel the divisor's extra
/// places from the remainder, and offset the two shifts in k.
#[cfg_attr(not(debug_assertions), inline(always))]
#[expect(
    clippy::indexing_slicing,
    reason = "padding uses at most 33 places and the compact shift at most 36"
)]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires short::operand(a,da), short::operand(b,db), short::table(powers),
    ensures 33+db <= z.2+da <= 34+db, z.2 <= 67, newton::input(z.0 as int), z.1 < b,
        a as int*vstd::arithmetic::power::pow(10,z.2 as nat) == z.0 as int*b+z.1,
))]
pub(super) const fn scaled_division(
    a: u128,
    b: u128,
    da: usize,
    db: usize,
    powers: &[u128; 39],
) -> (u128, u128, usize) {
    // With a short divisor, even the extra digit fits in u128.
    if db <= 4 {
        let k = 33 + db - da;
        let p = powers[k];
        #[cfg(verus_keep_ghost)]
        proof! { short::small(a as int,b as int,da as nat,db as nat,p as int); }
        let m = a * p;
        let extra = m < b * 1_000_000_000_000_000_000_000_000_000_000_000;
        let n = if extra { m * 10 } else { m };
        #[cfg(verus_keep_ghost)]
        proof! { short::compact(a as int,b as int,k as nat,m as int,extra); }
        return (n / b, n % b, k + extra as usize);
    }
    let x = powers[34 - da];
    let y = powers[34 - db];
    #[cfg(verus_keep_ghost)]
    proof! {
        short::pad(a as int,da as nat,x as int);
        short::pad(b as int,db as nat,y as int);
    }
    let (q, r, shift) = full_division(a * x, b * y, false);
    #[cfg(verus_keep_ghost)]
    proof! {
        short::cancel(a as int,b as int,da as nat,db as nat,x as int,y as int,
                      shift as nat,q as int,r as int);
    }
    (q, r / y, shift + db - da)
}

/// Check the seed bound independently of the correction that can
/// mask a seed error. Exercise both sides of the 80-bit shift.
#[test]
fn narrow_seed_residual() {
    use ruint::aliases::U256;

    let scale = U256::from(1) << 172usize;
    let bound = U256::from(1) << 114usize;
    let lo = 10u128.pow(33);
    let hi = 10 * lo - 1;
    for h in [(lo >> 80) + 1, 1 << 30, 1 << 31, 1 << 32, hi >> 80] {
        let edge = h << 80;
        for b in [lo, edge - 1, edge, edge + 1, hi] {
            let seed = narrow_seed(b);
            let product = U256::from(seed) * U256::from(b);
            assert!(product <= scale && scale - product < bound, "{b}");
        }
    }
}

#[cfg(test)]
mod tests {
    use ruint::aliases::U256;

    use super::{full_division, power, scaled_division, split, split_words};
    use crate::bounded::compact::compact_digits;

    /// Compare every pair of digit lengths against independent U256
    /// division. The endpoint pairs include shifts zero and 67.
    #[test]
    fn shorter_division() {
        let low = U256::from(10u128.pow(33));
        let ten = U256::from(10);
        let mut shifts = 0u128;
        for da in 1..=34 {
            for db in 1..=34 {
                let x = 10u128.pow(da - 1);
                let y = 10u128.pow(db - 1);
                for a in [x, x + 1, 7 * x - 1, 10 * x - 1] {
                    for b in [y, y + 1, 3 * y, 10 * y - 1] {
                        let (q, r, k) = scaled_division(
                            a,
                            b,
                            compact_digits(a),
                            compact_digits(b),
                            &crate::bounded::compact::POW10,
                        );
                        let mut m = U256::from(a);
                        let d = U256::from(b);
                        let mut places = 0;
                        while m < low * d {
                            m *= ten;
                            places += 1;
                        }
                        assert_eq!(k, places, "{a}/{b}");
                        assert_eq!((U256::from(q), U256::from(r)), m.div_rem(d), "{a}/{b}");
                        shifts |= 1u128 << k;
                    }
                }
            }
        }
        assert_eq!(shifts, (1u128 << 68) - 1);
    }

    /// Check all 34-digit boundary pairs and a deterministic spread
    /// of interior pairs against exact four-limb division. Include both
    /// sides of the seed rounding boundary and both decimal shifts.
    #[test]
    fn reciprocal_division() {
        let check = |a: u128, b: u128| {
            let (q, rem, k) = full_division(a, b, false);
            assert_eq!(full_division(a, b, true), (q, rem, k), "{a}/{b}");
            assert_eq!(k, if a < b { 34 } else { 33 });
            let m = U256::from(a) * U256::from(10u128.pow(k as u32));
            assert_eq!(
                (U256::from(q), U256::from(rem)),
                m.div_rem(U256::from(b)),
                "{a}/{b}"
            );
        };
        let low = 10u128.pow(33);
        let max = low * 10 - 1;
        let step = 1u128 << 50;
        let boundary = (low / step + 1) * step;
        let narrow = ((low >> 80) + 1) << 80;
        let last = (max >> 80) << 80;
        let edges = [
            narrow - 1,
            narrow,
            narrow + 1,
            last - 1,
            last,
            last + 1,
            low,
            low + 1,
            boundary - 1,
            boundary,
            boundary + 1,
            1 << 110,
            1 << 111,
            1 << 112,
            max - 1,
            max,
        ];
        for a in edges {
            for b in edges {
                check(a, b);
            }
        }
        let mut state = 0x4816d10288a517b9u128;
        let mut next = || {
            state ^= state << 23;
            state ^= state >> 17;
            state ^= state << 26;
            low + state % (9 * low)
        };
        for _ in 0..4096 {
            check(next(), next());
            let boundary = (next() >> 80) << 80;
            if boundary > low + 1 && boundary < max - 1 {
                for b in [boundary - 1, boundary, boundary + 1] {
                    check(b - 1, b);
                    check(b + 1, b);
                }
            }
        }
    }

    /// An odd factor in the denominator makes the reciprocal inexact.
    /// Both scaled dividends have zero low words. The estimate is one
    /// low, so subtracting its product wraps and leaves exactly b.
    #[test]
    fn division_correction_across_word_boundary() {
        let a = 3u128 << 109;
        assert_eq!(full_division(a, 2 * a, false), (5 * 10u128.pow(33), 0, 34));
        assert_eq!(full_division(2 * a, a, false), (2 * 10u128.pow(33), 0, 33));
    }

    /// A dividend exactly at the word boundary has a zero low word.
    /// Subtracting the estimated product must wrap to a small residual.
    #[test]
    fn residual_across_word_boundary() {
        let small = 1u128 << 64;
        for k in 4..=18 {
            let d = 10u128.pow(k);
            assert_eq!(
                split(small, k as usize),
                ((small / d) as u64, (small % d) as u64)
            );
        }
        let large = U256::from_limbs([0, 0, 1, 0]);
        for k in 5..=34 {
            let d = U256::from(10u128.pow(k));
            let (q, r) = split_words(large.into_limbs(), power(k as usize));
            assert_eq!((U256::from(q), U256::from(r)), large.div_rem(d));
        }
    }

    /// Check the estimate and exact correction against integer division.
    #[test]
    fn each_decimal_cut() {
        for k in 1..=34 {
            let d = 10u128.pow(k);
            for r in [0, 1, d / 2 - 1, d / 2, d / 2 + 1, d - 1] {
                for q in [0, 1, 10u128.pow(16) - 1, 10u128.pow(33), 10u128.pow(34) - 1] {
                    let m = U256::from(q) * U256::from(d) + U256::from(r);
                    assert_eq!(split_words(m.into_limbs(), power(k as usize)), (q, r));
                    if k <= 18 && q < 10u128.pow(16) {
                        assert_eq!(split(q * d + r, k as usize), (q as u64, r as u64));
                    }
                }
            }
        }
    }
}
