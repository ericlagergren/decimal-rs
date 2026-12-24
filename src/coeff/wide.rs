//! Exact operations on large binary coefficients. Keep BigUint at the API
//! boundary. All arithmetic below that boundary borrows caller-owned buffers.
#![expect(
    clippy::indexing_slicing,
    reason = "loops visit the specified input widths and disjoint scratch ranges"
)]

use alloc::vec::Vec;

use num_bigint::BigUint;

mod divide;
/// Bind the shared reciprocal algorithm to this radix at compile time.
mod inverse {
    include!("inverse.rs");
}
pub(crate) use divide::quotient;
use divide::{fit, long, use_inverse};
mod ntt;
/// Bind Karatsuba and Toom to the local schoolbook kernel and digit operations.
mod recursive {
    include!("recursive.rs");
}
use recursive::{extended, kar};

use super::words::{clear, len, less};

/// Minimum balanced width for the coefficient adapter, in 64-bit limbs.
// Native comparisons with num-bigint 0.5.1 showed consistent medium-size
// gains on Neoverse N2. Retain the existing backend there on other CPUs.
const ENTRY: usize = if cfg!(target_arch = "aarch64") {
    128
} else {
    4096
};

/// At the first transform doubling the x86-64 crossover occurs later.
/// Keep this adapter policy separate from internal recursive products.
const fn eligible(width: u64) -> bool {
    width >= ENTRY as u64
        && width <= ntt::LIMIT as u64
        && (cfg!(target_arch = "aarch64") || width <= 4100 || width >= 6144)
}
/// Schoolbook to Karatsuba crossover.
const KAR: usize = 32;
/// Karatsuba to Toom-3 crossover.
const TOOM: usize = 192;
/// Minimum width to consider transforms.
const NTT: usize = 4096;

/// Join pairs of little-endian u32 digits without decimal conversion.
fn integer(a: &[u64]) -> BigUint {
    BigUint::new(
        a.iter()
            .flat_map(|&x| [x as u32, (x >> 32) as u32])
            .collect(),
    )
}

/// Preserve BigUint's short, sparse and unbalanced paths. Pad only the high end.
pub(crate) fn multiply(a: &BigUint, b: &BigUint) -> BigUint {
    let x = a.bits().div_ceil(64);
    let y = b.bits().div_ceil(64);
    let width = x.max(y);
    if !eligible(width)
        || x.abs_diff(y) > width / 16
        || a.trailing_zeros().is_some_and(|k| k >= 64)
        || b.trailing_zeros().is_some_and(|k| k >= 64)
    {
        return a * b;
    }
    let n = width as usize;
    let Some(mut words) = workspace(4 * n + space(n)) else {
        return a * b;
    };
    let (left, rest) = words.split_at_mut(n);
    let (right, rest) = rest.split_at_mut(n);
    let (out, scratch) = rest.split_at_mut(2 * n);
    for (slot, v) in left.iter_mut().zip(a.iter_u64_digits()) {
        *slot = v;
    }
    for (slot, v) in right.iter_mut().zip(b.iter_u64_digits()) {
        *slot = v;
    }
    product(out, left, right, scratch);
    integer(out)
}

/// Share a single transform input for a dense binary square. Retain
/// the original sparse, small and near-padding-cliff algorithms.
pub(crate) fn square(a: &BigUint) -> BigUint {
    let width = a.bits().div_ceil(64);
    if width < NTT as u64 || !eligible(width) || a.trailing_zeros().is_some_and(|k| k >= 64) {
        return multiply(a, a);
    }
    let n = width as usize;
    if overhang(n) || !use_transform(n) {
        return multiply(a, a);
    }
    let t = (2 * n).next_power_of_two();
    let Some(mut s) = workspace(7 * n + 2 * t) else {
        return a * a;
    };
    let (input, s) = s.split_at_mut(n);
    let (out, s) = s.split_at_mut(2 * n);
    for (slot, v) in input.iter_mut().zip(a.iter_u64_digits()) {
        *slot = v;
    }
    ntt::apply::<true>(out, input, input, s, t);
    integer(out)
}

/// Scratch words for a balanced product, including recursive temporaries.
const fn space(n: usize) -> usize {
    if n >= NTT {
        4 * n + 3 * (2 * n).next_power_of_two()
    } else {
        8 * n
    }
}

/// Split the double-width accumulator into its carry and low word.
const fn split(x: u128) -> (u64, u64) {
    ((x >> 64) as u64, x as u64)
}

/// A short overhang can reuse the preceding power-of-two product.
const fn overhang(n: usize) -> bool {
    n > NTT && !n.is_power_of_two() && n - (1 << n.ilog2()) <= 4
}

/// Keep the existing gap immediately after the first transform.
const fn use_transform(n: usize) -> bool {
    (n == NTT || n >= 5120) && n <= ntt::LIMIT
}

/// Multiply equal widths. The output has twice as many words as either input.
const fn product(out: &mut [u64], a: &[u64], b: &[u64], scratch: &mut [u64]) {
    let n = a.len();
    // Avoid doubling the transform for a few extra words. Near the
    // first jump in transform size, Toom can still be cheaper.
    if overhang(n) {
        extended(out, a, b, 1 << n.ilog2(), scratch);
    } else if use_transform(n) && scratch.len() >= space(n) {
        ntt::multiply(out, a, b, scratch, (2 * n).next_power_of_two());
    } else if n >= TOOM {
        recursive::toom(out, a, b, scratch);
    } else {
        kar(out, a, b, scratch);
    }
}

/// Add or subtract with propagation beyond the shorter argument.
#[inline]
const fn update<const SUB: bool>(a: &mut [u64], b: &[u64]) -> bool {
    update_in::<SUB>(a, b, false)
}
/// Include a carry or borrow from the preceding chunk.
#[inline]
const fn update_in<const SUB: bool>(a: &mut [u64], b: &[u64], mut c: bool) -> bool {
    let mut i = 0;
    while i < b.len() {
        if SUB {
            let (z, borrow) = sub(a[i], b[i], c);
            a[i] = z;
            c = borrow;
        } else {
            let (t, u) = a[i].overflowing_add(b[i]);
            let (r, v) = t.overflowing_add(c as u64);
            a[i] = r;
            c = u | v;
        }
        i += 1;
    }
    while c && i < a.len() {
        if SUB {
            c = a[i] == 0;
            a[i] = if c { u64::MAX } else { a[i] - 1 };
        } else {
            c = a[i] == u64::MAX;
            a[i] = if c { 0 } else { a[i] + 1 };
        }
        i += 1;
    }
    c
}

/// Schoolbook product, accumulating a row with one double-width temporary.
const fn school(z: &mut [u64], a: &[u64], b: &[u64]) {
    let n = b.len();
    clear(z.split_at_mut(n).0);
    let mut i = 0;
    while i < a.len() {
        let row = z.split_at_mut(i).1.split_at_mut(n + 1).0;
        let x = a[i];
        let mut c = 0u64;
        let mut j = 0;
        while j < n {
            (c, row[j]) = split(x as u128 * b[j] as u128 + row[j] as u128 + c as u128);
            j += 1;
        }
        row[n] = c;
        i += 1;
    }
}

/// Let the original implementation handle a workspace reservation failure.
fn workspace(n: usize) -> Option<Vec<u64>> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).ok()?;
    v.resize(n, 0);
    Some(v)
}

/// Join the binary digit and the small remainder before division.
#[inline]
const fn divide_digit<const D: u64>(r: u64, digit: u64) -> (u64, u64) {
    let word = ((r as u128) << 64) | digit as u128;
    ((word / D as u128) as u64, (word % D as u128) as u64)
}

/// Subtract with a separate borrow to handle MAX + 1.
const fn sub(x: u64, y: u64, b: bool) -> (u64, bool) {
    let (t, c) = x.overflowing_sub(y);
    let (r, d) = t.overflowing_sub(b as u64);
    (r, c | d)
}

#[cfg(test)]
mod tests;
