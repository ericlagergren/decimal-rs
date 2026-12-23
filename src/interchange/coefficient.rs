//! Exact reduction of aligned sums, products and quotients.

use ruint::aliases::U256;

use super::{
    encoding::{Decoded as Word, Format},
    reciprocal::{full_division, power, product_words, split, split_words},
};
use crate::{Rounding, Status, bounded::compact::compact_digits};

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
/// Approximate 2^236/b from below. The relative error of the
/// narrow seed is less than 7e-18.
/// One Newton step squares it, losing less than 10^34 * (7e-18)^2
/// = 0.49 quotient units before flooring the correction.
///
/// Dropping 108 bits of m costs less than 2^108/b < 1/3. Flooring the
/// reciprocal correction costs less than 2^118/2^128 = 1/1024 because
/// m < 10^68 < 2^226. Thus the estimate is exact or one low.
#[inline]
fn narrow_division(a: u128, b: u128) -> (u128, u128, usize) {
    let k = if a < b { 34 } else { 33 };
    let m = widening_mul(a, power(k).divisor);
    let seed = narrow_seed(b);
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

/// Supply the digit intervals and decimal powers checked separately
/// by the compact digit proof and the compile-time table check.
#[inline]
const fn scaled_division(a: u128, b: u128) -> (u128, u128, usize) {
    super::reciprocal::scaled_division(
        a,
        b,
        compact_digits(a),
        compact_digits(b),
        &crate::bounded::compact::POW10,
    )
}

impl Format {
    /// Recover the preferred exponent for an exact quotient, or round
    /// once from the full remainder for an inexact quotient.
    #[inline]
    pub(super) fn divide128(self, a: Word, b: Word, mode: Rounding) -> Option<(Word, Status)> {
        let parts = if a.coeff == b.coeff {
            (1, 0, 0)
        } else if a.coeff >= 10u128.pow(33) && b.coeff >= 10u128.pow(33) {
            if cfg!(target_arch = "aarch64") {
                narrow_division(a.coeff, b.coeff)
            } else {
                full_division(a.coeff, b.coeff)
            }
        } else {
            scaled_division(a.coeff, b.coeff)
        };
        self.finish_division128(a, b, parts, mode)
    }
}

/// Digits to drop from a 35–68 digit product. Full-width products
/// have 67 or 68 digits. Otherwise use the same bit-length estimate
/// as bounded::digits and compare the one ambiguous threshold.
#[inline]
fn product_cut(m: U256) -> usize {
    let p = const { 10u128.pow(34) };
    if m >= widening_mul(p / 10, p / 10) {
        return 33 + usize::from(m >= widening_mul(p, p / 10));
    }
    // 1233/4096 underestimates log10(2). Even at 226 bits the
    // error, including the truncated binary logarithm, is below 1.
    let lower = ((m.bit_len() - 1) * 1233) >> 12;
    let k = lower - 33;
    k + usize::from(m >= widening_mul(p, power(k).divisor))
}

/// Digits to discard from an oversized product that fits in u128.
#[inline]
fn compact_product_cut(m: u128, p: usize, limit: u128) -> usize {
    if p == 25 {
        compact_digits(m) - p
    } else if p > 16 {
        // Here 10^34 <= m < 10^39. Only four thresholds matter.
        1 + usize::from(m >= 10u128.pow(35))
            + usize::from(m >= 10u128.pow(36))
            + usize::from(m >= 10u128.pow(37))
            + usize::from(m >= 10u128.pow(38))
    } else if m >= (limit / 10) * (limit / 10) {
        p - usize::from(m < limit * (limit / 10))
    } else {
        compact_digits(m) - p
    }
}

/// A sum with one extra digit only needs the common carry path.
#[inline]
const fn sum_cut(m: u128, p: usize) -> usize {
    if m < 10 * power(p).divisor {
        1
    } else {
        compact_digits(m) - p
    }
}

impl Format {
    /// Decimal96 and decimal128 products may overflow u128. Their 39 to 68 digits
    /// always require reduction. Keep the wide temporaries out of the
    /// caller and retain the exact operands for range-boundary rounding.
    #[inline(never)]
    pub(super) fn wide_product(self, a: Word, b: Word, mode: Rounding) -> (Word, Status) {
        let m = widening_mul(a.coeff, b.coeff);
        let k = if self.p == 25 {
            // product_cut uses thresholds specialized for 34 digits.
            crate::bounded::digits(crate::bounded::Wide::from(m)) as usize - self.p
        } else {
            product_cut(m)
        };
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
        let k = compact_product_cut(m, self.p, limit);
        if self.p > 16 {
            let params = power(k);
            let (q, rem) = split_wide(U256::from(m), k);
            return self.round_reduced(neg, e + k as i64, q, rem, params.divisor, mode);
        }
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

impl Format {
    /// A full-width addend dominates when its exponent is at least
    /// 35 places higher. Split the product at the addend's quantum.
    /// Keep one extra decimal place for the sticky bit so an exact
    /// midpoint remains distinguishable from either neighbor.
    fn dominant_addend(
        self,
        x: U256,
        neg: bool,
        c: Word,
        gap: i64,
        mode: Rounding,
    ) -> Option<(Word, Status)> {
        const LIMIT: u128 = 10u128.pow(34);
        if c.coeff < LIMIT / 10 {
            return None;
        }
        let (hi, rem, d) = if gap > 68 {
            // The nonzero product contributes less than a tenth of a unit.
            (0, 1, 10)
        } else {
            let (q, r) = split_wide(x, 34);
            let scale = power((gap - 34) as usize).divisor;
            (q / scale, 10 * (q % scale) + u128::from(r != 0), 10 * scale)
        };
        // hi < 10^33. Borrow a unit for a nonzero negative fraction.
        let (m, rem) = if neg == c.neg {
            (c.coeff + hi, rem)
        } else if rem == 0 {
            (c.coeff - hi, 0)
        } else {
            (c.coeff - hi - 1, d - rem)
        };
        if !(LIMIT / 10..LIMIT).contains(&m) {
            // A change of decade needs a different rounding quantum.
            return None;
        }
        self.round_reduced(c.neg, c.exp, m, rem, d, mode)
    }

    /// Fuse finite decimal128 terms when the product exceeds u128.
    /// With 0 <= gap <= 34, each term is below 10^68 and their sum
    /// fits in 227 bits. No digit is discarded before cancellation.
    pub(super) fn fused128(
        self,
        a: Word,
        b: Word,
        c: Word,
        mode: Rounding,
    ) -> Option<(Word, Status)> {
        let e = a.exp + b.exp;
        let gap = c.exp - e;
        let x = widening_mul(a.coeff, b.coeff);
        let neg = a.neg ^ b.neg;
        if gap > 34 {
            return self.dominant_addend(x, neg, c, gap, mode);
        }
        let (y, tail) = if gap < 0 {
            // The product exceeds u128 and the addend contributes
            // less than 10^33 units. The product determines the sign
            // and at least one whole digit must still be dropped.
            let d = power((-gap).min(34) as usize).divisor;
            let tail = !c.coeff.is_multiple_of(d);
            let borrow = neg != c.neg && tail;
            (U256::from(c.coeff / d + u128::from(borrow)), tail)
        } else {
            (widening_mul(c.coeff, power(gap as usize).divisor), false)
        };
        let (m, neg) = if neg == c.neg {
            (x + y, neg)
        } else if x == y {
            return Some(self.round_exact(mode == Rounding::Floor, 0, e, mode));
        } else if x > y {
            (x - y, neg)
        } else {
            (y - x, c.neg)
        };

        const LIMIT: u128 = 10u128.pow(34);
        if m < U256::from(LIMIT) {
            return Some(self.round_exact(neg, m.wrapping_to(), e, mode));
        }
        let carry = widening_mul(LIMIT, LIMIT);
        if m >= carry {
            // A 69th digit needs a 35-place cut. Subtract the leading
            // 10^68 to stay in split_wide's domain. Fold the final
            // digit into the remainder before the only rounding.
            let (q, r) = split_wide(m - carry, 34);
            return self.round_reduced(
                neg,
                e + 35,
                LIMIT / 10 + q / 10,
                (q % 10) * LIMIT + r,
                10 * LIMIT,
                mode,
            );
        }
        let k = product_cut(m);
        let (q, rem) = split_wide(m, k);
        let d = power(k).divisor;
        // A positive fraction below one unit changes the decision
        // only at an exact division or an exact tie.
        let rem = if tail && (rem == 0 || rem == d / 2) {
            rem + 1
        } else {
            rem
        };
        self.round_reduced(neg, e + k as i64, q, rem, d, mode)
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
        let k = sum_cut(m, self.p);
        let (q, rem, d) = if k == 1 {
            (m / 10, m % 10, 10)
        } else if self.p <= 16 {
            if k > 18 {
                return None;
            }
            let (q, rem) = split(m, k);
            (u128::from(q), u128::from(rem), power(k).divisor)
        } else {
            // A u128 holds at most 39 decimal digits, so k <= 5.
            let d = power(k).divisor;
            (m / d, m % d, d)
        };
        self.round_reduced(neg, e + k as i64, q, rem, d, mode)
    }
}

#[cfg(test)]
mod tests {
    use ruint::aliases::U256;

    use super::{product_cut, split, split_wide};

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
                        let (q, r, k) = super::scaled_division(a, b);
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
            let (q, rem, k) = super::full_division(a, b);
            assert_eq!(super::narrow_division(a, b), (q, rem, k), "{a}/{b}");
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
        assert_eq!(super::full_division(a, 2 * a), (5 * 10u128.pow(33), 0, 34));
        assert_eq!(super::full_division(2 * a, a), (2 * 10u128.pow(33), 0, 33));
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

    /// Check each change of decade and the transition to the wide
    /// fallback for a sum that would discard more than 18 places.
    #[test]
    fn compact_cut_transitions() {
        use crate::{
            Rounding,
            bounded::{Value, Wide},
            interchange::{Bid32, Bid64, Bid128},
        };

        for f in [Bid32::FORMAT, Bid64::FORMAT, Bid128::FORMAT] {
            let limit = 10u128.pow(f.p as u32);
            for digits in f.p + 1..=39 {
                let lo = 10u128.pow((digits - 1) as u32);
                let hi = 10u128
                    .checked_pow(digits as u32)
                    .map_or(u128::MAX, |x| x - 1);
                for m in [lo, lo + 1, hi] {
                    let k = digits - f.p;
                    assert_eq!(super::sum_cut(m, f.p), k);
                    if digits <= 2 * f.p {
                        assert_eq!(super::compact_product_cut(m, f.p, limit), k);
                    }
                    let mode = Rounding::HalfEven;
                    let result = f.reduce_sum(true, m, 0, mode);
                    if f.p <= 16 && k > 18 {
                        assert!(result.is_none());
                    } else {
                        let (x, s) = result.unwrap();
                        let (y, t) = f.round(Value::new(true, Wide::from(m), 0), mode);
                        assert_eq!(
                            (x.kind, x.neg, x.exp, x.coeff, s),
                            (y.kind, y.neg, y.exp, y.coeff, t)
                        );
                    }
                }
            }
        }
    }

    /// Compare the decimal128 estimate with repeated division on both
    /// sides of every change in binary length in the reduction range.
    #[test]
    fn product_bit_boundaries() {
        let one = U256::from(1);
        let ten = U256::from(10);
        let limit = U256::from(10u128.pow(34));
        for i in 113usize..=226 {
            let bit = one << i;
            for m in [bit - one, bit, bit + one] {
                if m < limit || m >= limit * limit {
                    continue;
                }
                let mut x = m;
                let mut k = 0;
                while x >= limit {
                    x /= ten;
                    k += 1;
                }
                assert_eq!(product_cut(m), k);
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

/// Check aligned sums and products for every interchange precision.
#[cfg(kani)]
mod proofs {
    use super::{compact_product_cut, power, sum_cut};
    use crate::bounded::compact::POW10;

    /// Keep each format constant while the magnitude is symbolic.
    #[kani::proof]
    fn compact_cuts() {
        let m: u128 = kani::any();
        check_compact::<7>(m);
        check_compact::<16>(m);
        check_compact::<34>(m);
    }

    /// A correct cut leaves exactly P decimal digits. The last
    /// representable decade has no u128 upper threshold.
    fn check_compact<const P: usize>(m: u128) {
        let limit = power(P).divisor;
        assert_eq!(limit, POW10[P]);
        if m < limit {
            return;
        }
        let k = sum_cut(m, P);
        assert!(k > 0 && k + P <= 39);
        assert!(P != 34 || k <= 5);
        assert!(POW10[P + k - 1] <= m);
        assert!(P + k == 39 || m < POW10[P + k]);
        if P == 34 || m < limit * limit {
            let cut = compact_product_cut(m, P, limit);
            assert!(cut == k && cut <= P);
        }
    }

    /// Compare from the most significant limb, independently of U256 ordering.
    fn at_least(a: [u64; 4], i: usize) -> bool {
        let t = crate::bounded::POWERS[i].into_limbs();
        for j in (0..4).rev() {
            if a[j] != t[j] {
                return a[j] > t[j];
            }
        }
        true
    }

    /// Every 35–68 digit magnitude, including values that cannot be
    /// expressed as products of two decimal128 coefficients.
    #[kani::proof]
    #[kani::unwind(6)]
    fn wide_product_cut() {
        let a: [u64; 4] = kani::any();
        kani::assume(at_least(a, 34) && !at_least(a, 68));
        let k = super::product_cut(ruint::aliases::U256::from_limbs(a));
        assert!((1..=34).contains(&k));
        assert!(at_least(a, 33 + k) && !at_least(a, 34 + k));
    }
}
