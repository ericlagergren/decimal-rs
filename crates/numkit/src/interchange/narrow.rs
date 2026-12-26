//! Rounding of coefficients that stay in one u128.

use super::reciprocal::{power, split, split_words};
use crate::{Rounding, midpoint::compare_half};

/// Split off 18 digits.
#[inline]
pub(crate) const fn split_group(m: u128) -> (u128, u64) {
    let (q, r) = split_words([m as u64, (m >> 64) as u64, 0, 0], power(18));
    (q, r as u64)
}

/// Drop k places, 1 <= k <= 34, and round once. The quotient must be
/// below 10^34. Also report whether any nonzero digit was lost.
#[inline]
pub(super) const fn rounded(neg: bool, m: u128, k: usize, r: Rounding) -> (u128, bool) {
    // The quotient must be in range for split.
    if k <= 18 && m < power(k + 16).divisor {
        let (q, rem) = split(m, k);
        if rem == 0 {
            return (q as u128, false);
        }
        let half = compare_half(rem as u128, power(k).divisor);
        return (
            (q + r.increment(neg, (q % 10) as u8, half) as u64) as u128,
            true,
        );
    }
    let (q, rem) = split_words([m as u64, (m >> 64) as u64, 0, 0], power(k));
    if rem == 0 {
        return (q, false);
    }
    let half = compare_half(rem, power(k).divisor);
    (q + r.increment(neg, (q % 10) as u8, half) as u128, true)
}

#[cfg(test)]
pub(super) mod tests {
    /// Powers of ten, their neighbors, midpoints and both word sizes.
    pub(in crate::interchange) fn coefficients(p: u32) -> impl Iterator<Item = u128> {
        (0..p).flat_map(|k| {
            let ten = 10u128.pow(k);
            [
                ten,
                10 * ten - 1,
                5 * ten,
                5 * ten + 1,
                15 * ten,
                25 * ten,
                123 * (ten / 100) + 7,
            ]
        })
    }
}
