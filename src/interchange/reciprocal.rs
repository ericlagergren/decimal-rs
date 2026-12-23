//! Reciprocal parameters shared by interchange arithmetic and DPD packing.
//!
//! For M < d·10^p, d = 10^k, let a = floor(log2(d)), n = M >> a
//! and c = floor(2^(w+a)/d). Compute q = (n*c) >> w. Both truncations
//! round down. Before flooring n*c / 2^w the error is bounded by
//! 2^a/d + n/2^w < 2^a/d + 2·10^p/2^w < 1 (checked below).
//! Thus q is exact or one low and the residual is less than 2d. Only
//! the low word of M - q*d is needed to correct both q and the remainder.

/// Precomputed parameters for division by a decimal power.
#[derive(Clone, Copy)]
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
