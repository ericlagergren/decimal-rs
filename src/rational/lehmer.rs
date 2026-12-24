//! Lehmer reduction for promoted magnitudes. Only the two scratch vectors
//! are updated during a batch. No fixed-width operation calls this module.
use alloc::vec::Vec;
use core::mem::swap;

use crate::{BigUint, cancel};

/// Coefficients of a linear combination of the two original magnitudes.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Row(i128, i128);

/// First row of the identity.
const TOP: Row = Row(1, 0);
/// Second row of the identity.
const BOTTOM: Row = Row(0, 1);

/// Predict Euclidean steps from equally scaled leading words. Given
/// A = x*S + a, B = y*S + b, where a,b are in [0,S), the discarded
/// contribution to row (u,v) is bounded by (|u|+|v|)*S. A successful
/// guard makes the full remainder positive. It need not be the least
/// remainder: subtracting any positive multiple preserves gcd and lowers
/// the sum. The cap keeps even a 64-bit trial quotient safe in i128.
const fn batch(mut x: u64, mut y: u64) -> (Row, Row) {
    let (mut first, mut second) = (TOP, BOTTOM);
    while y != 0 {
        let q = (x / y) as i128;
        let r = x % y;
        let u = first.0 - q * second.0;
        let v = first.1 - q * second.1;
        let error = u.abs() + v.abs();
        if error > i32::MAX as i128 || (r as i128) < error {
            break;
        }
        (first, second) = (second, Row(u, v));
        (x, y) = (y, r);
    }
    (first, second)
}

/// Convert little-endian scratch limbs to the portable BigUint constructor.
fn pack(words: &[u64]) -> BigUint {
    BigUint::new(
        words
            .iter()
            .flat_map(|&x| [x as u32, (x >> 32) as u32])
            .collect(),
    )
}

/// At most two limbs, in little-endian order.
fn short(words: &[u64]) -> u128 {
    debug_assert!(words.len() <= 2);
    words.iter().rev().fold(0, |a, &w| (a << 64) | w as u128)
}

/// Remove high zero limbs before comparing lengths.
fn trim(words: &mut Vec<u64>) {
    while words.last() == Some(&0) {
        words.pop();
    }
}

/// Evaluate both rows before overwriting either input. The signed carry
/// is the floor quotient by 2^64. Even including the carry each linear
/// combination has magnitude at most 2^31 * 2^64.
fn apply(a: &mut Vec<u64>, b: &mut Vec<u64>, f: Row, s: Row) {
    b.resize(a.len(), 0);
    let (mut c, mut d) = (0_i128, 0_i128);
    for (x, y) in a.iter_mut().zip(b.iter_mut()) {
        let (p, q) = (*x as i128, *y as i128);
        c += f.0 * p + f.1 * q;
        d += s.0 * p + s.1 * q;
        *x = c as u64;
        *y = d as u64;
        c >>= 64;
        d >>= 64;
    }
    debug_assert_eq!((c, d), (0, 0));
    trim(a);
    trim(b);
}

/// Euclidean fallback for very unequal operands and ambiguous prefixes.
fn remainder(a: &[u64], b: &[u64]) -> Vec<u64> {
    (pack(a) % pack(b)).to_u64_digits()
}

/// Reduce two unsigned integers, finishing in the shared machine kernel.
pub(super) fn gcd(a: &BigUint, b: &BigUint) -> BigUint {
    let (mut a, mut b) = (a.to_u64_digits(), b.to_u64_digits());
    loop {
        if a.len() < b.len() || (a.len() == b.len() && a.iter().rev().lt(b.iter().rev())) {
            swap(&mut a, &mut b);
        }
        if b.is_empty() {
            return pack(&a);
        }
        if a.len() <= 2 {
            return BigUint::from(cancel::gcd(short(&a), short(&b)));
        }
        if let [divisor] = b.as_slice() {
            let v = *divisor as u128;
            let r = a.iter().rev().fold(0, |r, &w| ((r << 64) | w as u128) % v);
            return BigUint::from(cancel::gcd(v, r));
        }
        let mut lhs = a.iter().rev().copied();
        let mut rhs = b.iter().rev().copied();
        let high = lhs.next().unwrap_or_default();
        let shift = 64 - high.leading_zeros();
        let top = if a.len() == b.len() {
            rhs.next().unwrap_or_default()
        } else {
            0
        };
        let x = (((high as u128) << 64 | lhs.next().unwrap_or_default() as u128) >> shift) as u64;
        let y = if a.len() - b.len() <= 1 {
            (((top as u128) << 64 | rhs.next().unwrap_or_default() as u128) >> shift) as u64
        } else {
            0
        };
        let (f, s) = batch(x, y);
        if f == TOP {
            a = remainder(&a, &b);
        } else {
            apply(&mut a, &mut b, f, s);
        }
    }
}

#[cfg(test)]
mod tests {
    use num_integer::Integer;

    use super::{BigUint, gcd};

    fn check(a: &BigUint, b: &BigUint) {
        assert_eq!(gcd(a, b), a.gcd(b));
        assert_eq!(gcd(b, a), a.gcd(b));
    }

    #[test]
    fn boundaries_and_skew() {
        for bits in [128usize, 129, 191, 192, 193, 255, 256, 257, 511, 1024, 4096] {
            let p = BigUint::from(1u8) << bits;
            for b in [
                BigUint::ZERO,
                BigUint::from(u64::MAX),
                &p - 1u8,
                &p + 1u8,
                &p << 173usize,
            ] {
                check(&(&p + 1u8), &b);
            }
            check(&(&p * 21u8), &(&p * 35u8));
        }
    }

    #[test]
    fn long_batches_and_shared_factors() {
        let (mut a, mut b) = (BigUint::from(1u8), BigUint::from(2u8));
        for i in 0..3100 {
            if i % 113 == 0 {
                check(&a, &b);
                check(&(&a * 105u8), &(&b * 105u8));
            }
            (a, b) = (&a + &b, a);
        }
    }

    #[test]
    fn mixed_limbs() {
        let mut seed = 813647u64;
        let mut sample = |n| {
            BigUint::new(
                (0..n)
                    .map(|_| {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        seed as u32
                    })
                    .collect(),
            )
        };
        for i in 0..360 {
            check(&sample(5 + i % 61), &sample(5 + i % 59));
        }
    }
}
