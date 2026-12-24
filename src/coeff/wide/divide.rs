//! Burnikel–Ziegler division with variable quotient blocks and one guard limb.
//! Retaining one extra high divisor word bounds the error even for a very
//! small leading word. Normalize only the trial digits at the leaves.
use num_bigint::BigUint;
use num_integer::Integer;

use super::{
    KAR, clear, integer, inverse, less, ntt, product, school, space, update, update_in, workspace,
};
use crate::limbs::{inverse_pair, three_by_two};

/// Below this many quotient digits the leaf is cheaper than a balanced split.
const RECURSIVE: usize = 96;
/// Minimum short quotient to use a truncated divisor.
const TRUNCATED: usize = 64;

/// Amortize setup across full quotient windows only.
pub(super) const fn use_inverse(n: usize, m: usize) -> bool {
    if m < super::NTT || n <= m {
        return false;
    }
    let windows = (n - m) / m;
    let base = 1usize << m.ilog2();
    // Near a power of two the full products have almost no padding.
    // Between those regions keep the cheaper half-width recursive products.
    let extra = m - base;
    // At the first transform size, four windows did not amortize
    // setup on the x86-64 runner. Use the conservative rule off ARM64.
    let ready = windows >= 12 || (windows >= 4 && (cfg!(target_arch = "aarch64") || m >= 8192));
    (ready && (extra <= 4 || extra >= 3 * base / 4)) || (windows >= 12 && extra >= base / 2)
}

/// Divide positive magnitudes. Preserve the original small and single-word paths.
pub(crate) fn quotient(a: &BigUint, b: &BigUint) -> (BigUint, BigUint) {
    let m = b.bits().div_ceil(64);
    if m < 128 || m > ntt::LIMIT as u64 {
        return a.div_rem(b);
    }
    let n = a.bits().div_ceil(64);
    if n < m + TRUNCATED as u64 || n > ntt::LIMIT as u64 {
        return a.div_rem(b);
    }
    let (n, m) = (n as usize, m as usize);
    let w = (n - m).min(m.div_ceil(2));
    let work = if use_inverse(n, m) {
        21 * m + 6
    } else {
        3 * w + space(w)
    };
    let Some(mut words) = workspace(2 * n + 1 + work) else {
        return a.div_rem(b);
    };
    let (u, rest) = words.split_at_mut(n);
    let (v, rest) = rest.split_at_mut(m);
    let (q, s) = rest.split_at_mut(n - m + 1);
    for (slot, word) in u.iter_mut().zip(a.iter_u64_digits()) {
        *slot = word;
    }
    for (slot, word) in v.iter_mut().zip(b.iter_u64_digits()) {
        *slot = word;
    }
    divide(u, v, q, s);
    (integer(q), integer(&u[..m]))
}

/// Word i of x shifted left by shift < 64, including the carry at x.len().
const fn shifted(x: &[u64], i: usize, shift: u32) -> u64 {
    let lo = if i < x.len() { x[i] << shift } else { 0 };
    if shift == 0 || i == 0 {
        lo
    } else {
        lo | (x[i - 1] >> (64 - shift))
    }
}

/// Estimate from a normalized three-by-two prefix. Subtract against the
/// unshifted divisor, then repair the sole possible overestimate.
pub(super) const fn long(u: &mut [u64], d: &[u64], q: &mut [u64]) {
    let m = d.len();
    let shift = d[m - 1].leading_zeros();
    let top = ((shifted(d, m - 1, shift) as u128) << 64) | shifted(d, m - 2, shift) as u128;
    let inv = inverse_pair(top);
    let mut j = q.len();
    while j > 0 {
        j -= 1;
        let x = u.split_at_mut(j).1;
        let prefix = ((shifted(x, m, shift) as u128) << 64) | shifted(x, m - 1, shift) as u128;
        let mut digit = if prefix < top {
            three_by_two(prefix, shifted(x, m - 2, shift), top, inv).0
        } else {
            u64::MAX
        };
        let mut carry = 0;
        let mut i = 0;
        while i < m {
            let t = d[i] as u128 * digit as u128 + carry as u128;
            let (z, c) = x[i].overflowing_sub(t as u64);
            x[i] = z;
            carry = (t >> 64) as u64 + c as u64;
            i += 1;
        }
        let high = if x.len() > m {
            let h = x[m];
            x[m] = 0;
            h
        } else {
            0
        };
        if high < carry {
            digit -= 1;
            update::<false>(x.split_at_mut(m).0, d);
        }
        q[j] = digit;
    }
}

/// Multiply a final short divisor fragment by a longer quotient block.
/// Each accumulated prefix fits its own output width, so the carry cannot
/// propagate past the most recent chunk. Two fragment widths fit in pad.
const fn rectangular(out: &mut [u64], q: &[u64], tail: &[u64], pad: &mut [u64], s: &mut [u64]) {
    let t = tail.len();
    let temp = pad.split_at_mut(2 * t).0;
    clear(out);
    let mut offset = 0;
    while offset < q.len() {
        let rest = q.split_at(offset).1;
        let used = if rest.len() >= t {
            product(temp, rest.split_at(t).0, tail, s);
            2 * t
        } else {
            let width = rest.len() + t;
            school(temp.split_at_mut(width).0, rest, tail);
            width
        };
        let overflow = update::<false>(
            out.split_at_mut(offset).1.split_at_mut(used).0,
            temp.split_at(used).0,
        );
        debug_assert!(!overflow);
        offset += t;
    }
}

/// Subtract q times the omitted tail in chunks, retaining one signed guard digit.
const fn subtract_tail(u: &mut [u64], tail: &[u64], q: &[u64], s: &mut [u64]) {
    let k = q.len();
    let (prod, s) = s.split_at_mut(2 * k);
    let (pad, s) = s.split_at_mut(k);
    // Process disjoint product intervals in two passes. Even an all-zero
    // tail of the dividend can propagate a borrow only linearly per pass.
    let mut start = 0;
    while start < 2 * k && start < tail.len() {
        let mut j = start;
        let mut debt = false;
        while j < tail.len() {
            let rest = tail.split_at(j).1;
            let t = if rest.len() < k { rest.len() } else { k };
            if t == k {
                product(prod, q, rest.split_at(k).0, s);
            } else if t < KAR {
                school(prod.split_at_mut(k + t).0, rest, q);
            } else if 2 * t <= k {
                rectangular(prod.split_at_mut(k + t).0, q, rest, pad, s);
            } else {
                let (lo, hi) = pad.split_at_mut(t);
                lo.copy_from_slice(rest);
                clear(hi);
                product(prod, q, pad, s);
            }
            let last = tail.len() - j <= 2 * k;
            let dst = u.split_at_mut(j).1;
            let window = if last { dst } else { dst.split_at_mut(2 * k).0 };
            debt = update_in::<true>(window, prod.split_at(k + t).0, debt);
            j += 2 * k;
        }
        start += k;
    }
}

/// Consume k digits when the high m digits of u are below v. The high prefix
/// D has k+1 digits, so q < B^k <= D. At most one full correction is needed.
const fn block(u: &mut [u64], v: &[u64], q: &mut [u64], s: &mut [u64]) {
    let m = v.len();
    let k = q.len();
    if k < 2 || m <= k + 1 {
        long(u, v, q);
        return;
    }
    let t = m - k - 1;
    let (tail, d) = v.split_at(t);
    let high = u.split_at_mut(t).1;
    let prefix = high.split_at(k).1;
    if less(prefix, d) {
        fit(high, d, q, s);
        u[m] = 0;
    } else {
        // Prefix equality. Clamping B^k to B^k-1 leaves D + the next k digits.
        debug_assert!(!less(d, prefix));
        let mut i = 0;
        while i < k {
            q[i] = u64::MAX;
            i += 1;
        }
        clear(high.split_at_mut(k).1);
        let carry = update::<false>(high.split_at_mut(k + 1).0, d);
        u[m] = carry as u64;
    }
    let signed = u.split_at_mut(m + 1).0;
    subtract_tail(signed, tail, q, s);
    if signed[m] == u64::MAX {
        update::<true>(q, &[1]);
        update::<false>(signed, v);
    }
    debug_assert!(signed[m] == 0);
}

/// Divide a window of m+k limbs by m, k <= m. Split the quotient, including
/// odd widths, with no rounding up to a multiple of the recursion depth.
const fn fit(u: &mut [u64], v: &[u64], q: &mut [u64], s: &mut [u64]) {
    let k = q.len();
    let m = v.len();
    if k < 8 {
        long(u, v, q);
        return;
    }
    if k <= m / 2 {
        if k >= TRUNCATED {
            block(u, v, q, s);
        } else {
            long(u, v, q);
        }
    } else if k >= RECURSIVE {
        let h = k / 2;
        let (q0, q1) = q.split_at_mut(h);
        block(u.split_at_mut(h).1, v, q1, s);
        block(u.split_at_mut(m + h).0, v, q0, s);
    } else {
        long(u, v, q);
    }
}

/// Produce the leading word and consume partial and full quotient windows.
const fn divide(u: &mut [u64], v: &[u64], q: &mut [u64], s: &mut [u64]) {
    let m = v.len();
    let mut k = q.len() - 1;
    let (mu, s) = if use_inverse(u.len(), m) {
        let (mu, t) = s.split_at_mut(m + 2);
        inverse::invert(v, mu, t);
        (Some(&*mu), t)
    } else {
        (None, s)
    };
    let top = u.split_at_mut(k).1;
    if less(top, v) {
        q[k] = 0;
    } else {
        long(top, v, q.split_at_mut(k).1);
    }
    // Strip a partial leading block first. A full leading zero block would
    // otherwise force a second recursive division for a 2m-by-m input.
    while k != 0 {
        let width = if k.is_multiple_of(m) { m } else { k % m };
        let i = k - width;
        let window = u.split_at_mut(i).1.split_at_mut(m + width).0;
        let out = q.split_at_mut(i).1.split_at_mut(width).0;
        if let Some(mu) = mu
            && width == m
        {
            inverse::barrett(window, v, out, mu, s);
        } else {
            fit(window, v, out, s);
        }
        k = i;
    }
}
