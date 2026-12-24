//! Exact unsigned reduction shared by decimal and rational arithmetic.

/// Binary gcd on nonzero odd words. Subtract before selecting the
/// smaller operand so counting low zeros can overlap the comparison.
/// Negation modulo 2^64 preserves the trailing zeros of a nonzero word.
const fn odd(mut a: u64, mut b: u64) -> u64 {
    while a != b {
        let shift = a.wrapping_sub(b).trailing_zeros();
        let d = a.abs_diff(b);
        b = if a < b { a } else { b };
        a = d >> shift;
    }
    a
}

/// GCD of two single-word magnitudes, including zero.
#[inline]
pub(crate) const fn word(a: u64, b: u64) -> u64 {
    if a == 0 || b == 0 {
        return a | b;
    }
    let shift = (a | b).trailing_zeros();
    odd(a >> a.trailing_zeros(), b >> b.trailing_zeros()) << shift
}

/// Strip the common power of two once. A wide pair switches to single
/// words as soon as both odd parts fit.
pub(crate) const fn gcd(mut a: u128, mut b: u128) -> u128 {
    if (a | b) >> 64 == 0 {
        return word(a as u64, b as u64) as u128;
    }
    if a == 0 || b == 0 {
        return a | b;
    }
    let shift = (a | b).trailing_zeros();
    a >>= a.trailing_zeros();
    b >>= b.trailing_zeros();
    if a == 1 || b == 1 {
        return 1 << shift;
    }
    while (a | b) > u64::MAX as u128 {
        // A long run of binary subtractions against a short divisor
        // costs more than one remainder. Finish entirely in registers.
        if a <= u64::MAX as u128 || b <= u64::MAX as u128 {
            let (large, small) = if a < b { (b, a) } else { (a, b) };
            let r = (large % small) as u64;
            if r == 0 {
                return small << shift;
            }
            return (odd(small as u64, r >> r.trailing_zeros()) as u128) << shift;
        }
        if a == b {
            return a << shift;
        }
        let zeros = a.wrapping_sub(b).trailing_zeros();
        let d = a.abs_diff(b);
        b = if a < b { a } else { b };
        a = d >> zeros;
    }
    (odd(a as u64, b as u64) as u128) << shift
}

/// Divide out a known common factor. The caller supplies a nonzero divisor.
pub(crate) const fn exact(n: u128, factor: u128) -> u128 {
    if factor == 1 {
        return n;
    }
    debug_assert!(n.is_multiple_of(factor));
    if factor.is_power_of_two() {
        return n >> factor.trailing_zeros();
    }
    if n <= u64::MAX as u128 && factor <= u64::MAX as u128 {
        return (n as u64 / factor as u64) as u128;
    }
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
