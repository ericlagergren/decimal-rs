//! Exact reduction of aligned sums, products and quotients.

use ruint::aliases::U256;

use super::reciprocal::{power, product_words};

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
pub(super) const fn sqrt128(m: u128, shift: usize) -> (u128, u128) {
    const K: usize = 52;
    const MASK: u128 = (1 << K) - 1;
    let k = 2 * shift;
    let n = widening_mul(
        m * power(k.saturating_sub(34)).divisor,
        power(if k < 34 { k } else { 34 }).divisor,
    );
    let [lo, hi, _, _] = n.into_limbs();
    let low = lo as u128 | ((hi as u128) << 64);
    let [lo, hi, _, _] = n.wrapping_shr(2 * K).into_limbs();
    let a = lo as u128 | ((hi as u128) << 64);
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

#[cfg(test)]
mod tests {
    use ruint::aliases::U256;

    use super::super::reciprocal::{full_division, power, scaled_division, split, split_words};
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
