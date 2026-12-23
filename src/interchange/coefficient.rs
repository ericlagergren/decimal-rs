//! Exact coefficient reduction for normal interchange results.
//!
//! For M < d·10^p, d = 10^k, let a = floor(log2(d)), n = M >> a
//! and c = floor(2^(w+a)/d). Compute q = (n*c) >> w. Both truncations
//! round down. Before flooring n*c / 2^w the error is bounded by
//! 2^a/d + n/2^w < 2^a/d + 2·10^p/2^w < 1 (checked below).
//! Thus q is exact or one low and the residual is less than 2d. Only
//! the low word of M - q*d is needed to correct both q and the remainder.

use ruint::aliases::U256;

use super::encoding::{Decoded as Word, Format};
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

/// Precomputed parameters for division by a decimal power.
#[derive(Clone, Copy)]
struct Reciprocal {
    /// 10^k.
    divisor: u128,
    /// Floor of the binary logarithm of the divisor.
    shift: usize,
    /// Floor of 2^(128+shift) / divisor. The high half gives the 64-bit multiplier.
    multiplier: u128,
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
const fn power(k: usize) -> Reciprocal {
    POWERS[k]
}

/// Split off k digits, 1 <= k <= 18, with a quotient below 10^16.
/// Both the shifted dividend and the residual fit in 64 bits.
#[inline]
const fn split(m: u128, k: usize) -> (u64, u64) {
    let Reciprocal {
        divisor,
        shift,
        multiplier,
    } = power(k);
    let d = divisor as u64;
    let q = (((m >> shift) * (multiplier >> 64)) >> 64) as u64;
    let r = (m as u64).wrapping_sub(q.wrapping_mul(d));
    if r >= d { (q + 1, r - d) } else { (q, r) }
}

/// Split off k digits, 1 <= k <= 34, with a quotient below 10^34.
#[inline]
fn split_wide(m: U256, k: usize) -> (u128, u128) {
    let Reciprocal {
        divisor,
        shift,
        multiplier,
    } = power(k);
    let n = (m >> shift).wrapping_to::<u128>();
    let q = (widening_mul(n, multiplier) >> 128usize).wrapping_to::<u128>();
    let r = m
        .wrapping_to::<u128>()
        .wrapping_sub(q.wrapping_mul(divisor));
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

    /// Only non-fused finite products can discard digits here.
    #[inline]
    pub(super) fn reduce_product(
        self,
        a: Word,
        b: Word,
        small: Option<u128>,
        mode: Rounding,
    ) -> Option<(Word, Status)> {
        let (q, rem, k) = if self.p <= 16 {
            let m = small?;
            let limit = power(self.p).divisor;
            if m < limit {
                return None;
            }
            let k = if m >= (limit / 10) * (limit / 10) {
                self.p - usize::from(m < limit * (limit / 10))
            } else {
                m.ilog10() as usize + 1 - self.p
            };
            let (q, rem) = split(m, k);
            (u128::from(q), u128::from(rem), k)
        } else {
            let m = match small {
                Some(v) if v < 10u128.pow(34) => return None,
                Some(v) => U256::from(v),
                None => widening_mul(a.coeff, b.coeff),
            };
            let k = product_cut(m);
            let (q, rem) = split_wide(m, k);
            (q, rem, k)
        };
        self.round_reduced(
            a.neg ^ b.neg,
            a.exp + b.exp + k as i64,
            q,
            rem,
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
