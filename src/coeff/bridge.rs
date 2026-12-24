//! Convert at binary API boundaries using shared powers of B^(32·2^j).
use alloc::{vec, vec::Vec};

use num_bigint::BigUint;

use super::{
    Coeff,
    radix::{BASE, divide, inverse},
};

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
            powers.push(super::wide::multiply(last, last));
        }
    }
    powers
}

/// Join the two halves using the power corresponding to the low width.
fn join(words: &[u64], ladder: &[BigUint]) -> BigUint {
    let Some((base, lower)) = ladder.split_last() else {
        // Horner in a reusable binary buffer, with one BigUint construction.
        let mut buf = [0u64; LEAF];
        let mut used = 0;
        for &d in words.iter().rev() {
            let (active, rest) = buf.split_at_mut(used);
            let mut carry = d;
            for w in active {
                let t = *w as u128 * BASE as u128 + carry as u128;
                *w = t as u64;
                carry = (t >> 64) as u64;
            }
            if carry != 0
                && let Some(slot) = rest.first_mut()
            {
                *slot = carry;
                used += 1;
            }
        }
        return BigUint::new(
            buf.split_at(used)
                .0
                .iter()
                .flat_map(|&v| [v as u32, (v >> 32) as u32])
                .collect(),
        );
    };
    let mid = LEAF << lower.len();
    if words.len() <= mid {
        return join(words, lower);
    }
    let (lo, hi) = words.split_at(mid);
    super::wide::multiply(&join(hi, lower), base) + join(lo, lower)
}

/// Export a nonzero magnitude to BigUint.
pub(super) fn export(words: &[u64]) -> BigUint {
    join(words, &powers(words.len()))
}

/// Convert at most LEAF binary words by appending one binary word at
/// a time. Each temporary is below B*2^64, the reciprocal divider bound.
pub(crate) fn leaf(words: &[u64]) -> Coeff {
    let mut out = Vec::with_capacity(words.len() + 1);
    for &digit in words.iter().rev() {
        let mut carry = digit;
        for w in &mut out {
            let t = ((*w as u128) << 64) | carry as u128;
            (carry, *w) = divide(t, BASE, inverse(BASE));
        }
        if carry >= BASE {
            out.push(carry - BASE);
            out.push(1);
        } else if carry != 0 {
            out.push(carry);
        }
    }
    Coeff::pack(out)
}

/// Recompose binary chunks by multiplying decimal limbs by powers of
/// 2^(64*LEAF). Zero chunks vanish without division.
fn combine(words: &[u64], ladder: &[Coeff]) -> Coeff {
    let Some((base, lower)) = ladder.split_last() else {
        return leaf(words);
    };
    let mid = LEAF << lower.len();
    if words.len() <= mid {
        return combine(words, lower);
    }
    let (lo, hi) = words.split_at(mid);
    let upper = combine(hi, lower).mul(base);
    if lo.iter().all(|&x| x == 0) {
        return upper;
    }
    upper.add(&combine(lo, lower))
}

/// Import via a balanced tree of decimal products.
pub(crate) fn import(n: &BigUint) -> Coeff {
    let words = n.to_u64_digits();
    let mut ladder = vec![];
    if words.len() > LEAF {
        ladder.push(Coeff::pow_word(2, 64 * LEAF));
        while LEAF << ladder.len() < words.len() {
            let Some(last) = ladder.last() else { break };
            ladder.push(last.mul(last));
        }
    }
    combine(&words, &ladder)
}
