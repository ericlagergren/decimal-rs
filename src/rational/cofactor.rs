//! Low-to-high integer division for known exact rational cofactors.
use alloc::vec::Vec;

use crate::BigUint;

/// Six precision doublings starting from an inverse modulo two.
const fn inverse(d: u64) -> u64 {
    let mut v = 1u64;
    let mut i = 0;
    while i < 6 {
        v = v.wrapping_mul(2u64.wrapping_sub(d.wrapping_mul(v)));
        i += 1;
    }
    v
}

/// Divide by a known nonzero factor. Remove its powers of two in the
/// digit stream. The low product digit then uniquely determines the
/// next quotient digit because the remaining factor is odd.
pub(super) fn word(n: &BigUint, factor: u64) -> BigUint {
    debug_assert_ne!(factor, 0);
    let shift = factor.trailing_zeros();
    let d = factor >> shift;
    if d == 1 {
        return n >> shift;
    }
    let inv = inverse(d);
    let mut words = n.iter_u64_digits();
    let mut digits = Vec::with_capacity(words.len() * 2);
    let mut carry = 0u64;
    let mut emit = |x: u64| {
        let q = x.wrapping_sub(carry).wrapping_mul(inv);
        let product = q as u128 * d as u128 + carry as u128;
        debug_assert_eq!(product as u64, x);
        carry = (product >> 64) as u64;
        digits.push(q as u32);
        digits.push((q >> 32) as u32);
    };
    if shift == 0 {
        for x in words {
            emit(x);
        }
    } else if let Some(mut prev) = words.next() {
        for x in words {
            emit((prev >> shift) | (x << (64 - shift)));
            prev = x;
        }
        emit(prev >> shift);
    }
    debug_assert_eq!(carry, 0);
    BigUint::new(digits)
}

#[cfg(test)]
mod tests {
    use super::{BigUint, inverse, word};

    #[test]
    fn exact_stream() {
        for bits in [0usize, 63, 64, 65, 127, 128, 129, 511, 512, 513, 4096] {
            let p = BigUint::from(1u8) << bits;
            for q in [&p - 1u8, p.clone(), &p + 1u8] {
                for k in 0..64 {
                    for d in [1u64 << k, u64::MAX << k, 0x974be3dff169bba3u64 << k] {
                        let odd = d >> k;
                        assert_eq!(odd.wrapping_mul(inverse(odd)), 1);
                        assert_eq!(word(&(&q * d), d), q);
                    }
                }
            }
        }
    }
}
