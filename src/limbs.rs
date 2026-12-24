//! Fixed-width integers as little-endian `[u64; N]`, for any N.
//!
//! Every function is a `const fn` with loops of constant length, so that
//! one source serves all widths and both evaluation modes. A product or an
//! aligned sum has 2N limbs, passed as a low and a high half.
#![expect(
    clippy::indexing_slicing,
    reason = "loops visit exactly the limbs of each array, and table bounds are documented"
)]

/// Powers of ten in one word.
pub(crate) const TEN: [u64; 20] = {
    let mut table = [1; 20];
    let mut i = 1;
    while i < 20 {
        table[i] = table[i - 1] * 10;
        i += 1;
    }
    table
};

/// Whether all limbs are zero.
#[inline(always)]
pub(crate) const fn is_zero<const N: usize>(a: &[u64; N]) -> bool {
    let (mut any, mut i) = (0, 0);
    while i < N {
        any |= a[i];
        i += 1;
    }
    any == 0
}

/// Widen one word.
#[inline(always)]
pub(crate) const fn word<const N: usize>(x: u64) -> [u64; N] {
    let mut z = [0; N];
    z[0] = x;
    z
}

/// Sum and carry.
#[inline(always)]
pub(crate) const fn add<const N: usize>(a: [u64; N], b: [u64; N], carry: bool) -> ([u64; N], bool) {
    let (mut z, mut c, mut i) = ([0; N], carry, 0);
    while i < N {
        let (s, x) = a[i].overflowing_add(b[i]);
        let (s, y) = s.overflowing_add(c as u64);
        z[i] = s;
        c = x | y;
        i += 1;
    }
    (z, c)
}

/// Difference and borrow. The borrow alone is the comparison a < b.
#[inline(always)]
pub(crate) const fn sub<const N: usize>(
    a: [u64; N],
    b: [u64; N],
    borrow: bool,
) -> ([u64; N], bool) {
    let (mut z, mut c, mut i) = ([0; N], borrow, 0);
    while i < N {
        let (s, x) = a[i].overflowing_sub(b[i]);
        let (s, y) = s.overflowing_sub(c as u64);
        z[i] = s;
        c = x | y;
        i += 1;
    }
    (z, c)
}

/// Complement every limb if the flag is set.
#[inline(always)]
const fn flip<const N: usize>(a: [u64; N], flag: bool) -> [u64; N] {
    let (mask, mut z, mut i) = (0u64.wrapping_sub(flag as u64), a, 0);
    while i < N {
        z[i] ^= mask;
        i += 1;
    }
    z
}

/// Choose without a branch.
#[inline(always)]
pub(crate) const fn select<const N: usize>(first: bool, a: [u64; N], b: [u64; N]) -> [u64; N] {
    let (mask, mut z, mut i) = (0u64.wrapping_sub(first as u64), [0; N], 0);
    while i < N {
        z[i] = (a[i] & mask) | (b[i] & !mask);
        i += 1;
    }
    z
}

/// Double, shifting in a low bit. Also return the bit shifted out.
#[inline(always)]
pub(crate) const fn double<const N: usize>(a: [u64; N], low: bool) -> ([u64; N], bool) {
    let (mut z, mut c, mut i) = ([0; N], low as u64, 0);
    while i < N {
        z[i] = a[i] << 1 | c;
        c = a[i] >> 63;
        i += 1;
    }
    (z, c != 0)
}

/// Position of the highest set bit plus one.
#[inline(always)]
pub(crate) const fn bits<const N: usize>(a: &[u64; N]) -> u32 {
    let mut i = N;
    while i > 0 {
        i -= 1;
        if a[i] != 0 {
            return 64 * i as u32 + 64 - a[i].leading_zeros();
        }
    }
    0
}

/// Compute a × d + c, and the limb carried out.
#[inline(always)]
pub(crate) const fn scale<const N: usize>(a: [u64; N], d: u64, c: u64) -> ([u64; N], u64) {
    let (mut z, mut c, mut i) = ([0; N], c, 0);
    while i < N {
        let t = a[i] as u128 * d as u128 + c as u128;
        z[i] = t as u64;
        c = (t >> 64) as u64;
        i += 1;
    }
    (z, c)
}

/// Exact product.
#[inline(always)]
pub(crate) const fn mul<const N: usize>(a: [u64; N], b: [u64; N]) -> ([u64; N], [u64; N]) {
    let (mut lo, mut hi) = ([0; N], [0; N]);
    let mut i = 0;
    while i < N {
        let (mut c, mut j) = (0u64, 0);
        while j < N {
            let k = i + j;
            let old = if k < N { lo[k] } else { hi[k - N] };
            let t = a[j] as u128 * b[i] as u128 + old as u128 + c as u128;
            if k < N {
                lo[k] = t as u64;
            } else {
                hi[k - N] = t as u64;
            }
            c = (t >> 64) as u64;
            j += 1;
        }
        hi[i] = c;
        i += 1;
    }
    (lo, hi)
}

/// Product modulo 2^(64 N).
#[inline(always)]
const fn mul_low<const N: usize>(a: [u64; N], b: [u64; N]) -> [u64; N] {
    let (mut z, mut i) = ([0; N], 0);
    while i < N {
        let (mut c, mut j) = (0u64, 0);
        while i + j < N {
            let t = a[j] as u128 * b[i] as u128 + z[i + j] as u128 + c as u128;
            z[i + j] = t as u64;
            c = (t >> 64) as u64;
            j += 1;
        }
        i += 1;
    }
    z
}

/// Low N limbs of a shifted 2N-limb value, for a shift below 64 N.
#[inline(always)]
const fn shift_right<const N: usize>(lo: [u64; N], hi: [u64; N], shift: u32) -> [u64; N] {
    // With one limb every shift is below 64.
    let skip = if N == 1 { 0 } else { (shift / 64) as usize };
    let s = shift % 64;
    let (mut z, mut i) = ([0; N], 0);
    while i < N {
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
        i += 1;
    }
    z
}

/// Low 2N limbs of the product with a 2N-limb value.
#[inline(always)]
pub(crate) const fn mul_wide<const N: usize>(
    a: [u64; N],
    b: &([u64; N], [u64; N]),
) -> ([u64; N], [u64; N]) {
    let (lo, hi) = mul(a, b.0);
    (lo, add(hi, mul_low(a, b.1), false).0)
}

/// Difference and borrow of 2N-limb values.
#[inline(always)]
pub(crate) const fn sub_pair<const N: usize>(
    a: ([u64; N], [u64; N]),
    b: &([u64; N], [u64; N]),
) -> (([u64; N], [u64; N]), bool) {
    let (lo, c) = sub(a.0, b.0, false);
    let (hi, c) = sub(a.1, b.1, c);
    ((lo, hi), c)
}

/// Add b to or subtract it from a, as 2N-limb magnitudes. Return the
/// magnitude of the result and whether it was negative. With one limb both
/// operands must stay below 2^126.
#[inline(always)]
pub(crate) const fn accumulate<const N: usize>(
    (lo, hi): ([u64; N], [u64; N]),
    b: ([u64; N], [u64; N]),
    subtract: bool,
) -> ([u64; N], [u64; N], bool) {
    if N == 1 {
        // One signed word avoids the carries between limbs.
        let x = lo[0] as i128 | (hi[0] as i128) << 64;
        let y = b.0[0] as i128 | (b.1[0] as i128) << 64;
        let z = x + if subtract { -y } else { y };
        let m = z.unsigned_abs();
        return (word(m as u64), word((m >> 64) as u64), z < 0);
    }
    let (lo, c) = add(lo, flip(b.0, subtract), subtract);
    let (hi, c) = add(hi, flip(b.1, subtract), c);
    // A subtraction without a carry is a negative number in two's complement.
    let negative = subtract && !c;
    let (lo, c) = add(flip(lo, negative), [0; N], negative);
    let (hi, _) = add(flip(hi, negative), [0; N], c);
    (lo, hi, negative)
}

/// Compare two 2N-limb values.
#[inline(always)]
pub(crate) const fn less<const N: usize>(
    a: ([u64; N], [u64; N]),
    b: &([u64; N], [u64; N]),
) -> bool {
    sub(a.1, b.1, sub(a.0, b.0, false).1).1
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
pub(crate) struct Reciprocal<const N: usize> {
    /// 10^k.
    pub(crate) divisor: [u64; N],
    /// The multiplier c.
    factor: [u64; N],
    /// The shift s.
    shift: u32,
}

/// The multiplier and shift of a [`Reciprocal`] whose divisor can need 2N
/// limbs. The same bounds hold, and the residual is taken modulo 2^(128 N).
#[derive(Clone, Copy)]
pub(crate) struct Far<const N: usize> {
    /// The multiplier c.
    factor: [u64; N],
    /// The shift s, which can exceed 64 N.
    shift: u32,
}

/// Quotient and remainder of a value and one word, with an incoming
/// remainder.
const fn unscale<const N: usize>(a: [u64; N], d: u64, rem: u64) -> ([u64; N], u64) {
    let (mut z, mut rem, mut i) = ([0; N], rem, N);
    while i > 0 {
        i -= 1;
        let t = (rem as u128) << 64 | a[i] as u128;
        z[i] = (t / d as u128) as u64;
        rem = (t % d as u128) as u64;
    }
    (z, rem)
}

/// Compute floor(2^(64 N + shift) / 10^k), which must fit in N limbs. The
/// floor of a quotient of floors is the floor of the whole quotient.
const fn invert<const N: usize>(shift: u32, k: usize) -> [u64; N] {
    let mut a = [[0; N]; 3];
    let at = (shift / 64) as usize;
    a[1 + at / N][at % N] = 1 << (shift % 64);
    let mut left = k;
    while left > 0 {
        let step = if left > 19 { 19 } else { left };
        let d = TEN[step];
        let (hi, rem) = unscale(a[2], d, 0);
        let (mid, rem) = unscale(a[1], d, rem);
        let (lo, _) = unscale(a[0], d, rem);
        a = [lo, mid, hi];
        left -= step;
    }
    assert!(is_zero(&a[1]) && is_zero(&a[2]));
    a[0]
}

/// Multipliers for 10^first and the powers after it, with quotients
/// below 10^p.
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
    let mut k = 0;
    while k < COUNT {
        let d = &powers[first + k];
        // The largest power of two below the divisor.
        let shift = if is_zero(&d.1) {
            bits(&d.0) - 1
        } else {
            half + bits(&d.1) - 1
        };
        // Doubled remainders must fit.
        assert!(shift + 2 < 2 * half);
        // The truncated dividend loses 2^s / d, and the truncated factor
        // less than 2 × 10^p / 2^(64 N). Their sum must not exceed one for
        // the quotient to be at most one low. Compare in units of
        // 2^(s - 63).
        let (mut top, mut i) = (0u64, 0);
        while i < 64 && i <= shift {
            let at = shift - i;
            let limb = (at / 64) as usize;
            let x = if limb < N { d.0[limb] } else { d.1[limb - N] };
            top |= ((x >> (at % 64)) & 1) << (63 - i);
            i += 1;
        }
        assert!(top - (1 << 63) > 2 * (powers[p].0[N - 1] + 1));
        let factor = invert(shift, first + k);
        t[k] = Far { factor, shift };
        k += 1;
    }
    t
}

/// Quotient below 10^p and 2N-limb remainder.
#[inline(always)]
pub(crate) const fn split_far<const N: usize>(
    m: ([u64; N], [u64; N]),
    t: &Far<N>,
    divisor: &([u64; N], [u64; N]),
) -> ([u64; N], ([u64; N], [u64; N])) {
    let half = 64 * N as u32;
    // Move a whole half first, which leaves a shift below 64 N.
    let (lo, hi) = if t.shift >= half { (m.1, [0; N]) } else { m };
    let (_, q) = mul(shift_right(lo, hi, t.shift % half), t.factor);
    let (rem, _) = sub_pair(m, &mul_wide(q, divisor));
    let (fixed, low) = sub_pair(rem, divisor);
    let q = add(q, [0; N], !low).0;
    (q, if low { rem } else { fixed })
}

/// Consecutive powers of ten, starting with one.
pub(crate) const fn powers<const N: usize, const COUNT: usize>() -> [([u64; N], [u64; N]); COUNT] {
    let mut t = [(word(1), [0; N]); COUNT];
    let mut i = 1;
    while i < COUNT {
        let (lo, c) = scale(t[i - 1].0, 10, 0);
        let (hi, c) = scale(t[i - 1].1, 10, c);
        assert!(c == 0);
        t[i] = (lo, hi);
        i += 1;
    }
    t
}

/// Reciprocals of consecutive powers for quotients of at most p digits.
/// The first entry is a placeholder, because a cut always drops a digit.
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
    while i < p {
        limit = scale(limit, 10, 0).0;
        i += 1;
    }
    // The second error term, 2 × 10^p / 2^(64 N), is below 1/500.
    assert!(bits(&scale(limit, 1000, 0).0) <= 64 * N as u32 && scale(limit, 1000, 0).1 == 0);
    let mut k = 1;
    while k < COUNT {
        d = scale(d, 10, 0).0;
        let shift = bits(&d) - 1;
        // The residual before correction is below 2 d.
        assert!(shift + 1 < 64 * N as u32);
        let mut bit = [0; N];
        bit[(shift / 64) as usize] = 1 << (shift % 64);
        // The first term, 2^s / d, is at most 499/500.
        let (small, large) = (scale(bit, 500, 0), scale(d, 499, 0));
        assert!(small.1 < large.1 || (small.1 == large.1 && !sub(large.0, small.0, false).1));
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
#[inline(always)]
pub(crate) const fn split<const N: usize>(
    (lo, hi): ([u64; N], [u64; N]),
    t: &Reciprocal<N>,
) -> ([u64; N], [u64; N]) {
    let (_, q) = mul(shift_right(lo, hi, t.shift), t.factor);
    let (rem, _) = sub(lo, mul_low(q, t.divisor), false);
    let (fixed, low) = sub(rem, t.divisor, false);
    (add(q, [0; N], !low).0, select(low, rem, fixed))
}

/// Decimal digits of a nonzero 2N-limb value, given consecutive powers.
#[inline(always)]
pub(crate) const fn digits<const N: usize>(
    a: ([u64; N], [u64; N]),
    powers: &[([u64; N], [u64; N])],
) -> usize {
    let n = if is_zero(&a.1) {
        bits(&a.0)
    } else {
        64 * N as u32 + bits(&a.1)
    };
    // 1233/4096 underestimates log10(2) by less than 5e-6. Up to 1024 bits
    // the estimate is the digit count or one less.
    let k = ((n * 1233) >> 12) as usize;
    k + !less(a, &powers[k]) as usize
}

#[cfg(test)]
mod tests {
    use ruint::Uint;

    use super::{accumulate, digits, far, mul, powers, reciprocals, split, split_far, sub};

    /// Edge limbs and a simple mixing generator.
    fn limb(state: &mut u64) -> u64 {
        *state = state.wrapping_mul(0xd134_2543_de82_ef95).wrapping_add(1);
        let x = *state ^ (*state >> 29);
        [0, 1, u64::MAX, 1 << 63, x, x, x >> 40, x][(x % 8) as usize]
    }

    /// Join halves as an independent integer type.
    fn join<const N: usize, const B: usize, const L: usize>(a: Pair<N>) -> Uint<B, L> {
        let mut z = [0; L];
        z[..N].copy_from_slice(&a.0);
        z[N..].copy_from_slice(&a.1);
        Uint::from_limbs(z)
    }
    type Pair<const N: usize> = ([u64; N], [u64; N]);

    fn check<const N: usize, const B: usize, const L: usize, const T: usize, const C: usize>(
        p: usize,
    ) {
        let (tens, cuts) = (powers::<N, T>(), reciprocals::<N, C>(p));
        let ten = Uint::<B, L>::from(10);
        let mut state = N as u64;
        for _ in 0..20_000 {
            let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
            let (a, b, c) = (next(), next(), next());
            let (x, y) = (join::<N, B, L>((a, [0; N])), join::<N, B, L>((b, [0; N])));
            assert_eq!(join::<N, B, L>(mul(a, b)), x * y);
            assert_eq!(sub(a, b, false).1, x < y);
            for subtract in [false, true] {
                let m = mul(a, [c[0] >> 1; N].map(|d| d >> 8));
                if N == 1 && m.1[0] >> 62 != 0 {
                    continue;
                }
                let (lo, hi, negative) = accumulate(m, (b, [0; N]), subtract);
                let (m, z) = (join::<N, B, L>(m), join::<N, B, L>((lo, hi)));
                let want = match (subtract, m >= y) {
                    (false, _) => (m + y, false),
                    (true, true) => (m - y, false),
                    (true, false) => (y - m, true),
                };
                if (z, negative) != want {
                    assert!(!subtract && m.checked_add(y).is_none(), "{m} {y}");
                }
            }
            for (k, t) in cuts.iter().enumerate().skip(1) {
                // Include the largest dividend and both sides of a multiple.
                let d = ten.pow(Uint::from(k));
                let bound = d * ten.pow(Uint::from(p));
                let (q, _) = (join::<N, B, L>((a, b)) % bound).div_rem(d);
                for m in [
                    bound - Uint::from(1),
                    q * d,
                    q * d + d - Uint::from(1),
                    q * d + x % d,
                ] {
                    let l = m.as_limbs();
                    let half = |i: usize| core::array::from_fn(|j| l[i + j]);
                    let (q, r) = split((half(0), half(N)), t);
                    let (u, v) = m.div_rem(d);
                    assert_eq!(join::<N, B, L>((q, [0; N])), u, "{m} / 10^{k}");
                    assert_eq!(join::<N, B, L>((r, [0; N])), v, "{m} % 10^{k}");
                    if !m.is_zero() {
                        let n = m.to_string().len();
                        assert_eq!(digits((half(0), half(N)), &tens), n);
                    }
                }
            }
        }
    }

    /// Longer cuts, whose divisor and remainder can fill both halves.
    fn check_far<const N: usize, const B: usize, const L: usize, const T: usize, const C: usize>(
        first: usize,
        p: usize,
    ) {
        let tens = powers::<N, T>();
        let cuts = far::<N, C>(p, first, &tens);
        let ten = Uint::<B, L>::from(10);
        let mut state = N as u64;
        for _ in 0..20_000 {
            let mut next = || core::array::from_fn::<u64, N, _>(|_| limb(&mut state));
            let x = join::<N, B, L>((next(), next()));
            for (i, t) in cuts.iter().enumerate() {
                let k = first + i;
                let d = ten.pow(Uint::from(k));
                let bound = ten.pow(Uint::from(2 * p));
                let bound = bound.min(d * ten.pow(Uint::from(p.min(2 * p - k))));
                let (q, _) = (x % bound).div_rem(d);
                for m in [
                    bound - Uint::from(1),
                    q * d,
                    q * d + d - Uint::from(1),
                    x % bound,
                ] {
                    let l = m.as_limbs();
                    let half = |i: usize| core::array::from_fn(|j| l[i + j]);
                    let (q, r) = split_far((half(0), half(N)), t, &tens[k]);
                    let (u, v) = m.div_rem(d);
                    assert_eq!(join::<N, B, L>((q, [0; N])), u, "{m} / 10^{k}");
                    assert_eq!(join::<N, B, L>(r), v, "{m} % 10^{k}");
                }
            }
        }
    }

    /// The first cut is the smallest precision that shares the limb count.
    #[test]
    fn far_cuts_match_ruint() {
        check_far::<1, 128, 2, 36, 25>(7, 16);
        check_far::<2, 256, 4, 72, 43>(25, 34);
        check_far::<4, 512, 8, 144, 70>(70, 70);
    }

    /// The largest cut is P + 2, for the precision that each width carries.
    #[test]
    fn arithmetic_matches_ruint() {
        check::<1, 128, 2, 36, 19>(16);
        check::<2, 256, 4, 72, 37>(34);
    }

    #[test]
    fn wide_arithmetic_matches_ruint() {
        check::<4, 512, 8, 144, 73>(70);
    }
}

/// The digit count decides how many digits a rounded result drops.
#[cfg(kani)]
mod proofs {
    use super::{digits, powers};

    /// Compare from the most significant limb, independently of `less`.
    fn at_least<const N: usize>(a: &([u64; N], [u64; N]), b: &([u64; N], [u64; N])) -> bool {
        for i in (0..2 * N).rev() {
            let (x, y) = if i < N {
                (a.0[i], b.0[i])
            } else {
                (a.1[i - N], b.1[i - N])
            };
            if x != y {
                return x > y;
            }
        }
        true
    }

    /// Every magnitude below 10^(COUNT - 1) has the counted decimal length,
    /// with no digits for zero.
    fn check<const N: usize, const COUNT: usize>(powers: &[([u64; N], [u64; N]); COUNT]) {
        let m = (kani::any(), kani::any());
        kani::assume(!at_least(&m, &powers[COUNT - 1]));
        let n = digits(m, powers);
        assert!(n < COUNT && !at_least(&m, &powers[n]));
        assert!(n == 0 || at_least(&m, &powers[n - 1]));
    }

    /// Through decimal64, whose products have at most 32 digits.
    #[kani::proof]
    #[kani::unwind(3)]
    fn digits_in_two_limbs() {
        const POWERS: [([u64; 1], [u64; 1]); 36] = powers();
        check(&POWERS);
    }

    /// Through decimal128, whose products have at most 68 digits.
    #[kani::proof]
    #[kani::unwind(5)]
    fn digits_in_four_limbs() {
        const POWERS: [([u64; 2], [u64; 2]); 72] = powers();
        check(&POWERS);
    }

    /// Through decimal256, whose products have at most 140 digits.
    #[kani::proof]
    #[kani::unwind(9)]
    fn digits_in_eight_limbs() {
        const POWERS: [([u64; 4], [u64; 4]); 144] = powers();
        check(&POWERS);
    }
}
