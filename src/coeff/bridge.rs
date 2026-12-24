//! Convert at binary API boundaries using shared powers of B^(32·2^j).
use alloc::{vec, vec::Vec};

use num_bigint::BigUint;
use num_integer::Integer;

use super::radix::BASE;

/// Direct leaves in a balanced conversion.
const LEAF: usize = 32;

/// A ladder entry is the radix raised to twice the previous width.
fn powers(width: usize) -> Vec<BigUint> {
    let mut powers = Vec::new();
    if width > LEAF {
        powers.push(BigUint::from(BASE).pow(LEAF as u32));
        while LEAF << powers.len() < width {
            let Some(last) = powers.last() else {
                break;
            };
            powers.push(last * last);
        }
    }
    powers
}

/// Join the two halves using the power corresponding to the low width.
fn join(words: &[u64], ladder: &[BigUint]) -> BigUint {
    let Some((base, lower)) = ladder.split_last() else {
        return words.iter().rev().fold(BigUint::ZERO, |a, &b| a * BASE + b);
    };
    let mid = LEAF << lower.len();
    if words.len() <= mid {
        return join(words, lower);
    }
    let (lo, hi) = words.split_at(mid);
    join(hi, lower) * base + join(lo, lower)
}

/// Export a nonzero magnitude to BigUint.
pub(super) fn export(words: &[u64]) -> BigUint {
    join(words, &powers(words.len()))
}

/// Split into a fixed low width and the remaining high width.
/// The pre-zeroed output retains all interior zeros.
fn unpack(n: &BigUint, out: &mut [u64], ladder: &[BigUint]) {
    if *n == BigUint::ZERO {
        return;
    }
    let Some((base, lower)) = ladder.split_last() else {
        for (slot, chunk) in out.iter_mut().zip(n.to_radix_le(10).chunks(19)) {
            *slot = chunk.iter().rev().fold(0, |a, &d| a * 10 + u64::from(d));
        }
        return;
    };
    let mid = LEAF << lower.len();
    if n < base || out.len() <= mid {
        unpack(n, out, lower);
        return;
    }
    let (q, r) = n.div_rem(base);
    let (lo, hi) = out.split_at_mut(mid);
    unpack(&r, lo, lower);
    unpack(&q, hi, lower);
}

/// Since B > 2^63, ceil(bits / 63) words always suffice.
pub(super) fn import(n: &BigUint) -> Vec<u64> {
    let width = n.bits().div_ceil(63) as usize;
    let mut out = vec![0; width];
    unpack(n, &mut out, &powers(width));
    out
}
