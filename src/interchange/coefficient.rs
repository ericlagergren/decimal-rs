//! Exact reduction of aligned sums, products and quotients.

use ruint::aliases::U256;

use super::{
    encoding::{Decoded as Word, Format},
    reciprocal::{power, product_words, split, split_words},
};
use crate::{Rounding, Status};

/// Exact product, including the high half.
#[inline]
const fn widening_mul(a: u128, b: u128) -> U256 {
    U256::from_limbs(product_words(a, b))
}

/// Integer root and remainder of N = m·10^(2·shift), normalized to
/// 10^66 <= N < 10^68. Split the decimal scaling at 34 so each factor
/// fits in u128. Only their product needs four limbs.
///
/// Use one divide-and-conquer square root step in radix B = 2^52.
/// Write N = a·B² + b·B + c, h = floor(sqrt(a)), and
/// (a - h²)·B + b = 2h·q + r. Then N - (h·B + q)² = r·B + c - q².
/// Here 2^57 <= h < 2^61. Since a - h² <= 2h, q <= B. The estimate
/// cannot be low (r·B + c < 2h·B), and a deficit of at most B² fits
/// in one downward correction since 2h·B - 1 > B².
#[inline]
pub(super) fn sqrt128(m: u128, shift: usize) -> (u128, u128) {
    const K: usize = 52;
    const MASK: u128 = (1 << K) - 1;
    let k = 2 * shift;
    let n = widening_mul(
        m * power(k.saturating_sub(34)).divisor,
        power(k.min(34)).divisor,
    );
    let a = (n >> (2 * K)).wrapping_to::<u128>();
    let low = n.wrapping_to::<u128>();
    let b = (low >> K) & MASK;
    let c = low & MASK;
    let h = a.isqrt();
    let t = ((a - h * h) << K) | b;
    let q = t / (2 * h);
    let r = t % (2 * h);
    let x = (h << K) + q;
    let residual = (r << K) | c;
    let square = q * q;
    if residual < square {
        (x - 1, residual + 2 * x - 1 - square)
    } else {
        (x, residual - square)
    }
}

/// Split off k digits, 1 <= k <= 34, with a quotient below 10^34.
#[inline]
const fn split_wide(m: U256, k: usize) -> (u128, u128) {
    split_words(m.into_limbs(), power(k))
}

/// Seed 2^172/b from below without a software u128 division on AArch64.
/// First estimate 2^143/b. Rounding b up loses less than 2^80/10^33
/// and flooring the division loses less than 2^-30 in relative terms.
/// Their sum is below 2.2e-9. One Newton step squares that error.
/// Dropping 52 bits of the residual and flooring the correction cost
/// less than 1 + 2^-28 units since s < 2^34. At scale 2^172/b > 2^59,
/// the relative error is below (2.2e-9)^2 + (1 + 2^-28)/2^59 < 7e-18.
#[inline]
const fn narrow_seed(b: u128) -> u128 {
    let high = ((b - 1) >> 80) as u64 + 1;
    let s = ((1u64 << 63) / high) as u128;
    // 0 <= 2^143 - s*b < 2^115. The low word is the entire residual.
    let residual = s.wrapping_mul(b).wrapping_neg();
    (s << 29) + ((s * (residual >> 52)) >> 62)
}

/// Divide two 34-digit coefficients. Their ratio lies strictly between
/// 0.1 and 10, so one comparison chooses the decimal shift. For the
/// scaled dividend m we have 10^33 <= m/b < 10^34.
///
/// Approximate 2^236/b from below. The wide seed rounds b up to a
/// multiple of 2^50 then truncates the quotient. Each loses less than
/// 2^-59 in relative terms. Both seeds therefore have error < 7e-18.
/// One Newton step squares it, losing less than 10^34 * (7e-18)^2
/// = 0.49 quotient units before flooring the correction.
///
/// Dropping 108 bits of m costs less than 2^108/b < 1/3. Flooring the
/// reciprocal correction costs less than 2^118/2^128 = 1/1024 because
/// m < 10^68 < 2^226. Thus the estimate is exact or one low.
#[inline]
fn full_division<const NARROW: bool>(a: u128, b: u128) -> (u128, u128, usize) {
    let k = if a < b { 34 } else { 33 };
    let m = widening_mul(a, power(k).divisor);
    let seed = if NARROW {
        narrow_seed(b)
    } else {
        let high = ((b - 1) >> 50) + 1;
        (1u128 << 122) / high
    };
    // 0 <= 2^172 - seed*b < 2^116, so the low word is sufficient.
    let residual = seed.wrapping_mul(b).wrapping_neg();
    let correction = (widening_mul(seed, residual) >> 108usize).wrapping_to::<u128>();
    let reciprocal = (seed << 64) + correction;
    let n = (m >> 108usize).wrapping_to::<u128>();
    let q = (widening_mul(n, reciprocal) >> 128usize).wrapping_to::<u128>();
    // The exact residual is below 2b, which also fits in one word.
    let r = m.wrapping_to::<u128>().wrapping_sub(q.wrapping_mul(b));
    if r >= b { (q + 1, r - b, k) } else { (q, r, k) }
}

/// For digit counts A and B, start with k = 33+B-A. The dividend has
/// 33+B digits and needs at most one further decimal shift. Splitting
/// k at 34 keeps both factors in u128 and the dividend below 10^68.
#[inline]
fn scaled_division(a: u128, b: u128) -> (u128, u128, usize) {
    let mut k = (33 + b.ilog10() - a.ilog10()) as usize;
    let mut m = widening_mul(
        a * power(k.saturating_sub(34)).divisor,
        power(k.min(34)).divisor,
    );
    if m < widening_mul(b, 10u128.pow(33)) {
        m *= U256::from(10);
        k += 1;
    }
    let (q, rem) = if m.bit_len() <= 128 {
        let v = m.wrapping_to::<u128>();
        (v / b, v % b)
    } else {
        let (q, rem) = m.div_rem(U256::from(b));
        (q.wrapping_to::<u128>(), rem.wrapping_to::<u128>())
    };
    (q, rem, k)
}

impl Format {
    /// Recover the preferred exponent for an exact quotient, or round
    /// once from the full remainder for an inexact quotient.
    #[inline]
    pub(super) fn divide128(self, a: Word, b: Word, mode: Rounding) -> Option<(Word, Status)> {
        let (mut q, rem, mut k) = if a.coeff == b.coeff {
            (1, 0, 0)
        } else if a.coeff >= 10u128.pow(33) && b.coeff >= 10u128.pow(33) {
            full_division::<{ cfg!(target_arch = "aarch64") }>(a.coeff, b.coeff)
        } else {
            scaled_division(a.coeff, b.coeff)
        };
        let neg = a.neg ^ b.neg;
        let preferred = a.exp - b.exp;
        if rem == 0 {
            // The quotient has at most 33 trailing zeros. Keep any
            // zeros already present at the preferred exponent.
            for step in [32, 16, 8, 4, 2, 1] {
                let d = power(step).divisor;
                if k >= step && q.is_multiple_of(d) {
                    q /= d;
                    k -= step;
                }
            }
            let e = preferred - k as i64;
            return (e >= 1 - self.emax && e <= self.etop())
                .then_some((Word::finite(neg, q, e), Status::EMPTY));
        }
        self.round_reduced(neg, preferred - k as i64, q, rem, b.coeff, mode)
    }
}

/// Digits to drop from a 35–68 digit product. Full-width products
/// have 67 or 68 digits. Otherwise use the same bit-length estimate
/// as bounded::digits and compare the one ambiguous threshold.
#[inline]
fn product_cut(m: U256) -> usize {
    let p = 10u128.pow(34);
    if m >= widening_mul(p / 10, p / 10) {
        return 33 + usize::from(m >= widening_mul(p, p / 10));
    }
    // 1233/4096 underestimates log10(2). Even at 226 bits the
    // error, including the truncated binary logarithm, is below 1.
    let lower = ((m.bit_len() - 1) * 1233) >> 12;
    let k = lower - 33;
    k + usize::from(m >= widening_mul(p, power(k).divisor))
}

impl Format {
    /// Only decimal128 products can overflow u128. Their 39 to 68 digits
    /// always require reduction. Keep the wide temporaries out of the
    /// caller and retain the exact operands for range-boundary rounding.
    #[inline(never)]
    pub(super) fn wide_product(self, a: Word, b: Word, mode: Rounding) -> (Word, Status) {
        let m = widening_mul(a.coeff, b.coeff);
        let k = product_cut(m);
        let (q, rem) = split_wide(m, k);
        if let Some(z) = self.round_reduced(
            a.neg ^ b.neg,
            a.exp + b.exp + k as i64,
            q,
            rem,
            power(k).divisor,
            mode,
        ) {
            return z;
        }
        self.round_product(a, b, None, mode)
    }

    /// Reduce a compact product if it exceeds the format precision.
    #[inline]
    pub(super) fn reduce_compact(
        self,
        neg: bool,
        m: u128,
        e: i64,
        mode: Rounding,
    ) -> Option<(Word, Status)> {
        let limit = power(self.p).divisor;
        if m < limit {
            return None;
        }
        if self.p > 16 {
            // Here 10^34 <= m < 10^39. Find the cut without a general
            // digit count, then normalize entirely in u128.
            let k = 1
                + usize::from(m >= 10u128.pow(35))
                + usize::from(m >= 10u128.pow(36))
                + usize::from(m >= 10u128.pow(37))
                + usize::from(m >= 10u128.pow(38));
            let params = power(k);
            let (q, rem) = split_wide(U256::from(m), k);
            return self.round_reduced(neg, e + k as i64, q, rem, params.divisor, mode);
        }
        let k = if m >= (limit / 10) * (limit / 10) {
            self.p - usize::from(m < limit * (limit / 10))
        } else {
            m.ilog10() as usize + 1 - self.p
        };
        let (q, rem) = split(m, k);
        self.round_reduced(
            neg,
            e + k as i64,
            u128::from(q),
            u128::from(rem),
            power(k).divisor,
            mode,
        )
    }
}

/// Exponent gaps through 38 can fit in a single u128.
#[inline]
pub(super) const fn align_power(k: usize) -> u128 {
    if k <= 34 {
        power(k).divisor
    } else {
        10u128.pow(k as u32)
    }
}

impl Format {
    /// Reduce a nonzero aligned sum with more than p digits. Most
    /// carries cost one division by ten. Longer alignments can use
    /// the same reciprocal as products when the residual fits in u64.
    #[inline]
    pub(super) fn reduce_sum(
        self,
        neg: bool,
        m: u128,
        e: i64,
        mode: Rounding,
    ) -> Option<(Word, Status)> {
        let (q, rem, d, k) = if m < 10 * power(self.p).divisor {
            (m / 10, m % 10, 10, 1)
        } else {
            let k = m.ilog10() as usize + 1 - self.p;
            if self.p <= 16 {
                if k > 18 {
                    return None;
                }
                let (q, rem) = split(m, k);
                (u128::from(q), u128::from(rem), power(k).divisor, k)
            } else {
                // A u128 holds at most 39 decimal digits, so k <= 5.
                let d = power(k).divisor;
                (m / d, m % d, d, k)
            }
        };
        self.round_reduced(neg, e + k as i64, q, rem, d, mode)
    }
}

#[cfg(test)]
mod tests {
    use ruint::aliases::U256;

    use super::{product_cut, split, split_wide};

    /// Check all 34-digit boundary pairs and a deterministic spread
    /// of interior pairs against exact four-limb division. Include both
    /// sides of the seed rounding boundary and both decimal shifts.
    #[test]
    fn reciprocal_division() {
        let check = |a: u128, b: u128| {
            let (q, rem, k) = super::full_division::<false>(a, b);
            assert_eq!(super::full_division::<true>(a, b), (q, rem, k), "{a}/{b}");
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

    /// Check the defining identity and floor bound across all input
    /// widths. Include exact squares and the correction immediately
    /// below the next power of ten.
    #[test]
    fn normalized_roots() {
        for digits in 1..=35 {
            let base = 10u128.pow(digits - 1);
            let shift = 33 - (digits as usize - 1) / 2;
            for m in [base, base + 1, 2 * base, 5 * base, 10 * base - 1] {
                let (q, rem) = super::sqrt128(m, shift);
                let n = U256::from(m) * U256::from(10).pow(U256::from(2 * shift));
                assert_eq!(U256::from(q) * U256::from(q) + U256::from(rem), n);
                assert!(rem <= 2 * q);
            }
        }
    }

    /// Cross-products with a carry through one or both middle limbs.
    #[test]
    fn product_limbs() {
        let b = 1u128 << 64;
        let values = [
            0,
            1,
            b - 1,
            b,
            b + 1,
            10u128.pow(34) - 1,
            u128::MAX - 1,
            u128::MAX,
        ];
        for a in values {
            for b in values {
                assert_eq!(super::widening_mul(a, b), U256::from(a) * U256::from(b));
            }
        }
    }

    /// Cross both cut transitions and the binary shift boundaries
    /// adjacent to them. Check the exact residual as well as the quotient.
    #[test]
    fn full_product_shifts() {
        let ten = U256::from(10);
        for digits in [66, 67] {
            let boundary = ten.pow(U256::from(digits));
            for shift in [super::power(33).shift, super::power(34).shift] {
                let step = U256::from(1) << shift;
                let start = boundary - boundary % step;
                for edge in [start, boundary, start + step] {
                    for m in [edge - U256::from(1), edge, edge + U256::from(1)] {
                        let k = if m < boundary {
                            digits - 34
                        } else {
                            digits - 33
                        };
                        assert_eq!(product_cut(m), k);
                        let (q, r) = m.div_rem(ten.pow(U256::from(k)));
                        assert_eq!(split_wide(m, k), (q.to::<u128>(), r.to::<u128>()));
                    }
                }
            }
        }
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
            let (q, r) = split_wide(large, k as usize);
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
                    assert_eq!(split_wide(m, k as usize), (q, r));
                    if q >= 10u128.pow(33) {
                        assert_eq!(product_cut(m), k as usize);
                    }
                    if k <= 18 && q < 10u128.pow(16) {
                        assert_eq!(split(q * d + r, k as usize), (q as u64, r as u64));
                    }
                }
            }
        }
    }
}
