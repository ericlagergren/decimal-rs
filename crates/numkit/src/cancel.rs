//! Reduce unsigned components before narrowing a decimal or rational result.
//!
//! Cancellation works on magnitudes, including the magnitude of the most
//! negative signed input. The caller handles the result sign.

/// The 64 possible odd residues below 128 in each dimension.
/// Compute by Euclid so the lookup is independent of the binary kernel.
#[expect(clippy::indexing_slicing, reason = "the loop bounds the index")]
static SMALL: [u8; 4096] = {
    let mut t = [0; 4096];
    let mut i = 0;
    while i < t.len() {
        let mut a = (2 * (i / 64) + 1) as u8;
        let mut b = (2 * (i % 64) + 1) as u8;
        while b != 0 {
            (a, b) = (b, a % b);
        }
        t[i] = a;
        i += 1;
    }
    t
};

/// One step on unequal odd words. The unsigned difference and its
/// two's complement have identical numbers of trailing zeros.
#[inline(always)]
pub(crate) const fn step(a: u64, b: u64) -> (u64, u64) {
    let z = a.wrapping_sub(b).trailing_zeros();
    (a.abs_diff(b).wrapping_shr(z), if a < b { a } else { b })
}

/// Binary GCD of positive odd words. End the dependency chain early
/// when both arguments fit in the 4 KiB terminal table.
#[inline]
#[expect(clippy::indexing_slicing, reason = "both odd arguments are below 128")]
pub(crate) const fn odd(mut a: u64, mut b: u64) -> u64 {
    while (a | b) >= 128 {
        if a == b {
            return a;
        }
        (a, b) = step(a, b);
    }
    SMALL[((a >> 1) * 64 + (b >> 1)) as usize] as u64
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

/// Accumulate a positive product minus a negative product and the
/// previous signed carry. Both products are unsigned 64-by-64. Their
/// difference plus the carry fits i128 because each multiplier is
/// below 2^63 and each input limb is below 2^64.
#[inline]
pub(crate) const fn difference(x: u64, a: u64, y: u64, b: u64, carry: i64) -> i128 {
    (x as u128 * a as u128) as i128 - (y as u128 * b as u128) as i128 + carry as i128
}
