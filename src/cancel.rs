//! Exact unsigned reduction shared by decimal and rational arithmetic.

/// Euclidean reduction. Once both arguments fit a word, avoid wide remainders.
pub(crate) const fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 && (a | b) > u64::MAX as u128 {
        (a, b) = (b, a % b);
    }
    if b == 0 {
        return a;
    }
    let (mut x, mut y) = (a as u64, b as u64);
    while y != 0 {
        (x, y) = (y, x % y);
    }
    x as u128
}

/// Divide out a known common factor. The caller supplies a nonzero divisor.
pub(crate) const fn exact(n: u128, factor: u128) -> u128 {
    if factor == 1 {
        return n;
    }
    debug_assert!(n.is_multiple_of(factor));
    n / factor
}

/// Return the two cofactors and the common factor. Keep (0,0) total.
pub(crate) const fn cancel(a: u128, b: u128) -> (u128, u128, u128) {
    let g = gcd(a, b);
    if g <= 1 {
        return (a, b, g);
    }
    (exact(a, g), exact(b, g), g)
}
