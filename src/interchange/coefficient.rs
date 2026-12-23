//! Exact reduction of aligned sums, products and quotients.

use ruint::aliases::U256;

use super::{
    encoding::{Decoded as Word, Format},
    reciprocal::{Reciprocal, power, split},
};
use crate::{Rounding, Status, midpoint::round_parts};

/// Exact product, including the high half.
#[inline]
const fn widening_mul(a: u128, b: u128) -> U256 {
    const LOW: u128 = u64::MAX as u128;
    let (al, ah) = (a & LOW, a >> 64);
    let (bl, bh) = (b & LOW, b >> 64);
    let ll = al * bl;
    let mid1 = ah * bl + (ll >> 64);
    let mid2 = al * bh + (mid1 & LOW);
    let hi = ah * bh + (mid1 >> 64) + (mid2 >> 64);
    U256::from_limbs([ll as u64, mid2 as u64, hi as u64, (hi >> 64) as u64])
}

/// Split off k digits, 1 <= k <= 34, with a quotient below 10^34.
#[inline]
fn split_wide(m: U256, k: usize) -> (u128, u128) {
    let params = power(k);
    // Two full decimal128 coefficients need a cut of 33 or 34 digits.
    // Both shifts can start at 109 bits. Even (10^68 - 1) >> 109
    // fits in 117 bits, so the last three bits can be shifted in u128.
    // Keep the variable-width U256 shift off this path.
    let n = if k >= 33 {
        const FIRST: usize = power(33).shift;
        let high = (m >> FIRST).wrapping_to::<u128>();
        if k == 34 {
            high >> (power(34).shift - FIRST)
        } else {
            high
        }
    } else {
        (m >> params.shift).wrapping_to::<u128>()
    };
    split_normalized(m.wrapping_to::<u128>(), n, params)
}

/// Given the low word and the shifted dividend, apply the same exact
/// reciprocal correction for compact and wide decimal128 products.
#[inline]
fn split_normalized(low: u128, n: u128, params: Reciprocal) -> (u128, u128) {
    let Reciprocal {
        divisor,
        multiplier,
        ..
    } = params;
    let q = (widening_mul(n, multiplier) >> 128usize).wrapping_to::<u128>();
    let r = low.wrapping_sub(q.wrapping_mul(divisor));
    if r >= divisor {
        (q + 1, r - divisor)
    } else {
        (q, r)
    }
}

impl Format {
    /// Scale two nonzero finite decimal128 coefficients to produce 34
    /// quotient digits. If their digit counts are A and B, start with
    /// k = 33+B-A. The dividend has 33+B digits and needs at most one
    /// further decimal shift. Splitting k at 34 keeps both factors in
    /// u128 and the final dividend below 10^68.
    #[inline]
    pub(super) fn divide128(self, a: Word, b: Word, mode: Rounding) -> Option<(Word, Status)> {
        let mut k = (33 + b.coeff.ilog10() - a.coeff.ilog10()) as usize;
        let mut m = widening_mul(
            a.coeff * power(k.saturating_sub(34)).divisor,
            power(k.min(34)).divisor,
        );
        if m < widening_mul(b.coeff, 10u128.pow(33)) {
            m *= U256::from(10);
            k += 1;
        }
        let (mut q, rem) = if m.bit_len() <= 128 {
            let v = m.wrapping_to::<u128>();
            (v / b.coeff, v % b.coeff)
        } else {
            let (q, rem) = m.div_rem(U256::from(b.coeff));
            (q.wrapping_to::<u128>(), rem.wrapping_to::<u128>())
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
    /// Round a p-digit coefficient with a known remainder. Etiny is
    /// normal at full precision. Leave room for a carry at the top.
    /// Other cases defer to the full range check on the exact input.
    #[inline]
    fn round_reduced(
        self,
        neg: bool,
        e: i64,
        q: u128,
        rem: u128,
        d: u128,
        mode: Rounding,
    ) -> Option<(Word, Status)> {
        if e < self.etiny() || e >= self.etop() {
            return None;
        }
        let mut coeff = round_parts(q, rem, d, neg, mode)?;
        let mut exp = e;
        if coeff == power(self.p).divisor {
            coeff /= 10;
            exp += 1;
        }
        let flags = if rem == 0 {
            Status::ROUNDED
        } else {
            Status::ROUNDED | Status::INEXACT
        };
        Some((Word::finite(neg, coeff, exp), flags))
    }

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
            let (q, rem) = split_normalized(m, m >> params.shift, params);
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
