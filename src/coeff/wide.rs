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
mod toom;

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

/// Multiply equal widths. The output has twice as many words as either input.
const fn product(out: &mut [u64], a: &[u64], b: &[u64], scratch: &mut [u64]) {
    let n = a.len();
    // Avoid doubling the transform for a few extra words. Near the
    // first jump in transform size, Toom can still be cheaper.
    if n > NTT && !n.is_power_of_two() && n - (1 << n.ilog2()) <= 4 {
        extended(out, a, b, 1 << n.ilog2(), scratch);
    } else if n >= NTT && (n <= 4096 || n >= 5120) && n <= ntt::LIMIT && scratch.len() >= space(n) {
        ntt::multiply(out, a, b, scratch, (2 * n).next_power_of_two());
    } else if n >= TOOM {
        toom::multiply(out, a, b, scratch);
    } else {
        kar(out, a, b, scratch);
    }
}

/// Zero the entire buffer.
const fn clear(a: &mut [u64]) {
    let mut i = 0;
    while i < a.len() {
        a[i] = 0;
        i += 1;
    }
}
/// Compare equal-length unsigned integers.
const fn less(a: &[u64], b: &[u64]) -> bool {
    let mut i = a.len();
    while i > 0 {
        i -= 1;
        if a[i] != b[i] {
            return a[i] < b[i];
        }
    }
    false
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

/// |lo-hi| in a single pass after comparison. The high half may be one shorter.
const fn difference(dst: &mut [u64], lo: &[u64], hi: &[u64]) -> bool {
    let n = lo.len();
    let m = hi.len();
    let neg = (n == m || lo[n - 1] == 0) && less(lo.split_at(m).0, hi);
    let mut borrow = false;
    let mut i = 0;
    while i < m {
        let (x, y) = if neg { (hi[i], lo[i]) } else { (lo[i], hi[i]) };
        let (z, c) = sub(x, y, borrow);
        dst[i] = z;
        borrow = c;
        i += 1;
    }
    if n > m {
        dst[m] = lo[m] - borrow as u64;
    }
    neg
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

/// Difference-form Karatsuba. Low and high products go straight into output.
const fn kar(z: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64]) {
    let n = a.len();
    if n < KAR {
        school(z, a, b);
        return;
    }
    let h = n.div_ceil(2);
    let (a0, a1) = a.split_at(h);
    let (b0, b1) = b.split_at(h);
    let (z0, z1) = z.split_at_mut(2 * h);
    kar(z0, a0, b0, s);
    kar(z1, a1, b1, s);
    let (mid, s) = s.split_at_mut(2 * h + 1);
    let (d, s) = s.split_at_mut(2 * h + 1);
    let (da, db) = mid.split_at_mut(2 * h).0.split_at_mut(h);
    let neg = difference(da, a0, a1) ^ difference(db, b0, b1);
    kar(d.split_at_mut(2 * h).0, da, db, s);
    d[2 * h] = 0;
    mid.split_at_mut(2 * h).0.copy_from_slice(z0);
    mid[2 * h] = 0;
    update::<false>(mid, z1);
    if neg {
        update::<false>(mid, d);
    } else {
        update::<true>(mid, d);
    }
    update::<false>(z.split_at_mut(h).1, mid);
}

/// Let the original implementation handle a workspace reservation failure.
fn workspace(n: usize) -> Option<Vec<u64>> {
    let mut v = Vec::new();
    v.try_reserve_exact(n).ok()?;
    v.resize(n, 0);
    Some(v)
}

/// Subtract with a separate borrow to handle MAX + 1.
const fn sub(x: u64, y: u64, b: bool) -> (u64, bool) {
    let (t, c) = x.overflowing_sub(y);
    let (r, d) = t.overflowing_sub(b as u64);
    (r, c | d)
}

/// Number of significant limbs.
const fn len(x: &[u64]) -> usize {
    let mut n = x.len();
    while n > 0 && x[n - 1] == 0 {
        n -= 1;
    }
    n
}
/// Add digit * x to the running product. The spill beyond x fits one limb.
const fn row(out: &mut [u64], x: &[u64], digit: u64) {
    if digit == 0 {
        return;
    }
    let mut carry = 0;
    let mut i = 0;
    while i < x.len() {
        (carry, out[i]) = split(x[i] as u128 * digit as u128 + out[i] as u128 + carry as u128);
        i += 1;
    }
    if carry != 0 {
        let overflow = update::<false>(out.split_at_mut(i).1, &[carry]);
        debug_assert!(!overflow);
    }
}

/// Product of two numbers with small overhangs. Keeping the main product at
/// width n avoids doubling the NTT length at a power-of-two boundary.
const fn extended(out: &mut [u64], x: &[u64], y: &[u64], n: usize, s: &mut [u64]) {
    let (lo, hi) = out.split_at_mut(2 * n);
    let a = x.split_at(n).0;
    product(lo, a, y.split_at(n).0, s);
    clear(hi);
    let mut i = n;
    while i < y.len() {
        row(out.split_at_mut(i).1, a, y[i]);
        i += 1;
    }
    i = n;
    while i < x.len() {
        row(out.split_at_mut(i).1, y, x[i]);
        i += 1;
    }
}

#[cfg(test)]
mod tests;
