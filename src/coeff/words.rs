//! Radix-independent operations on little-endian limb slices.
#![expect(
    clippy::indexing_slicing,
    reason = "all loops stay within the common operand width"
)]

/// Zero the entire buffer.
pub(super) const fn clear(a: &mut [u64]) {
    let mut i = 0;
    while i < a.len() {
        a[i] = 0;
        i += 1;
    }
}
/// Compare equal-length unsigned integers.
pub(super) const fn less(a: &[u64], b: &[u64]) -> bool {
    let mut i = a.len();
    while i > 0 {
        i -= 1;
        if a[i] != b[i] {
            return a[i] < b[i];
        }
    }
    false
}

/// Number of significant limbs.
pub(super) const fn len(x: &[u64]) -> usize {
    let mut n = x.len();
    while n > 0 && x[n - 1] == 0 {
        n -= 1;
    }
    n
}
