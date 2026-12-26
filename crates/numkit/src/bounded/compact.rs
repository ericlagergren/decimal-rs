//! Shared digit count for coefficients that fit in one u128.

/// All powers of ten representable as unsigned 128-bit integers.
#[expect(
    clippy::indexing_slicing,
    reason = "the compiler evaluates the entire table at build time"
)]
pub(crate) const POW10: [u128; 39] = {
    let mut p = [1; 39];
    let mut i = 1;
    while i < 39 {
        p[i] = p[i - 1] * 10;
        i += 1;
    }
    p
};

/// Check the decimal powers used by the digit and division proofs
/// in reverse, independently of the multiplication loop.
#[cfg(any(test, kani))]
const _: () = {
    let mut powers: &[u128] = &POW10;
    while let [rest @ .., x] = powers {
        if let [.., prev] = rest {
            assert!(*x / 10 == *prev && x.is_multiple_of(10));
        } else {
            assert!(*x == 1);
        }
        powers = rest;
    }
};

/// Count decimal digits, treating zero as a single digit.
#[inline]
#[expect(
    clippy::indexing_slicing,
    reason = "the bit length is at most 128, giving k <= 38"
)]
pub(crate) const fn compact_digits(v: u128) -> usize {
    // Estimate the decimal length from the binary length, then
    // correct against a single power of ten. As in rdfp, setting
    // the low bit handles zero without crossing a power of ten.
    let v = v | 1;
    let k = (((128 - v.leading_zeros()) * 1233) >> 12) as usize;
    k + (v >= POW10[k]) as usize
}
