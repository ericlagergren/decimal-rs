//! Variable-size quotient blocks. A guard limb replaces whole-array normalization.
use super::{B, BASE as RADIX, Error, long, split};
use crate::{PLAN, Plan, wide::product};

/// Crossover sizes in decimal limbs. Small values are clamped for termination.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tuning {
    /// Smallest operand for Karatsuba. Minimum 8.
    pub karatsuba: usize,
    /// Minimum quotient width for a balanced recursive split. Minimum 8.
    pub recursive: usize,
    /// Minimum quotient width for a truncated divisor. Minimum 8.
    pub truncated: usize,
}

/// Neoverse V3 calibration for AArch64.
#[cfg(target_arch = "aarch64")]
pub const DEFAULT: Tuning = Tuning {
    karatsuba: 24,
    recursive: 128,
    truncated: 64,
};

/// Xeon Platinum 8573C calibration for x86-64 and fallback on other targets.
#[cfg(not(target_arch = "aarch64"))]
pub const DEFAULT: Tuning = Tuning {
    karatsuba: 16,
    recursive: 96,
    truncated: 40,
};

/// Sufficient workspace in u64s for two n-limb factors, even with custom tuning.
/// Returns usize::MAX if the bound cannot be represented.
pub const fn mul_scratch_len(n: usize) -> usize {
    PLAN.mul_space(n)
}
pub(super) const fn kar_space(mut n: usize) -> usize {
    let mut w = 0usize;
    while n >= 8 {
        n = n.div_ceil(2);
        w = w.saturating_add(n.saturating_mul(4).saturating_add(2));
    }
    w
}

/// Conservative workspace in u64s for dividend and divisor lengths. Returns
/// usize::MAX on overflow. For significant lengths the bound scales with the
/// smaller of divisor and quotient. Trim the divisor before sizing for full speed.
pub const fn div_scratch_len(n: usize, m: usize) -> usize {
    PLAN.div_space(n, m)
}
pub(super) const fn workspace(w: usize, m: usize, p: Plan) -> usize {
    if w < 8 {
        0
    } else {
        let w = if w < m.div_ceil(2) { w } else { m.div_ceil(2) };
        w.saturating_mul(3).saturating_add(p.mul_space(w))
    }
}

/// Like [crate::div_rem], with optional caller-provided workspace. Small or empty
/// workspaces fall back to direct division. Scratch contents are unspecified.
///
/// # Errors
/// The same input and quotient capacity checks as [crate::div_rem] apply.
pub const fn div_rem_with_scratch(
    u: &mut [u64],
    v: &[u64],
    q: &mut [u64],
    scratch: &mut [u64],
) -> Result<(usize, usize), Error> {
    super::dispatch(u, v, q, scratch, PLAN, None)
}

/// Divide with explicit algorithm thresholds. See [div_rem_with_scratch].
///
/// # Errors
/// Returns the same errors as [crate::div_rem].
pub const fn div_rem_tuned(
    u: &mut [u64],
    v: &[u64],
    q: &mut [u64],
    scratch: &mut [u64],
    cfg: Tuning,
) -> Result<(usize, usize), Error> {
    super::dispatch(u, v, q, scratch, Plan::base(cfg), None)
}

/// Multiply equal-width arrays, writing their entire double-width product.
/// Returns false without writing for invalid digits or lengths. If scratch is
/// small the operation falls back to schoolbook multiplication.
pub const fn mul_into(a: &[u64], b: &[u64], out: &mut [u64], scratch: &mut [u64]) -> bool {
    crate::mul_with_plan(a, b, out, scratch, PLAN)
}
/// [mul_into] with a custom Karatsuba threshold.
pub const fn mul_tuned(
    a: &[u64],
    b: &[u64],
    out: &mut [u64],
    scratch: &mut [u64],
    cfg: Tuning,
) -> bool {
    crate::mul_with_plan(a, b, out, scratch, Plan::base(cfg))
}

pub(super) const fn clear(a: &mut [u64]) {
    let mut i = 0;
    while i < a.len() {
        a[i] = 0;
        i += 1;
    }
}
pub(super) const fn less(a: &[u64], b: &[u64]) -> bool {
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
pub(super) const fn update<const SUB: bool>(a: &mut [u64], b: &[u64]) -> bool {
    update_in::<SUB>(a, b, false)
}
#[inline]
const fn update_in<const SUB: bool>(a: &mut [u64], b: &[u64], mut c: bool) -> bool {
    let mut i = 0;
    while i < b.len() {
        if SUB {
            let (z, borrow) = a[i].overflowing_sub(b[i] + c as u64);
            a[i] = if borrow { z.wrapping_add(RADIX) } else { z };
            c = borrow;
        } else {
            let z = a[i] as u128 + b[i] as u128 + c as u128;
            c = z >= B;
            a[i] = (z as u64).wrapping_sub(if c { RADIX } else { 0 });
        }
        i += 1;
    }
    while c && i < a.len() {
        if SUB {
            c = a[i] == 0;
            a[i] = if c { RADIX - 1 } else { a[i] - 1 };
        } else {
            c = a[i] == RADIX - 1;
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
        let (z, c) = x.overflowing_sub(y + borrow as u64);
        dst[i] = if c { z.wrapping_add(RADIX) } else { z };
        borrow = c;
        i += 1;
    }
    if n > m {
        dst[m] = lo[m] - borrow as u64;
    }
    neg
}
/// Split x*y+slot independently of the previous limb's carry.
pub(super) const fn school(z: &mut [u64], a: &[u64], b: &[u64]) {
    let n = b.len();
    clear(z.split_at_mut(n).0);
    let mut i = 0;
    while i < a.len() {
        let row = z.split_at_mut(i).1.split_at_mut(n + 1).0;
        let x = a[i];
        let mut c = 0u64;
        let mut j = 0;
        while j < n {
            let (h, l) = split(x as u128 * b[j] as u128 + row[j] as u128);
            let v = l as u128 + c as u128;
            let over = v >= B;
            row[j] = (v as u64).wrapping_sub(if over { RADIX } else { 0 });
            c = h + over as u64;
            j += 1;
        }
        row[n] = c;
        i += 1;
    }
}

/// Difference-form Karatsuba. Low and high products go straight into output.
pub(super) const fn kar(z: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64], cut: usize) {
    let n = a.len();
    if n < cut || n < 8 {
        school(z, a, b);
        return;
    }
    let h = n.div_ceil(2);
    let (a0, a1) = a.split_at(h);
    let (b0, b1) = b.split_at(h);
    let (z0, z1) = z.split_at_mut(2 * h);
    kar(z0, a0, b0, s, cut);
    kar(z1, a1, b1, s, cut);
    let (mid, s) = s.split_at_mut(2 * h + 1);
    let (d, s) = s.split_at_mut(2 * h + 1);
    let (da, db) = mid.split_at_mut(2 * h).0.split_at_mut(h);
    let neg = difference(da, a0, a1) ^ difference(db, b0, b1);
    kar(d.split_at_mut(2 * h).0, da, db, s, cut);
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

/// Subtract q times the omitted tail in chunks, retaining one signed guard digit.
const fn subtract_tail(u: &mut [u64], tail: &[u64], q: &[u64], s: &mut [u64], cfg: Plan) {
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
                product(prod, q, rest.split_at(k).0, s, cfg);
            } else if t < cfg.small.karatsuba || t < 8 {
                school(prod.split_at_mut(k + t).0, rest, q);
            } else {
                let (lo, hi) = pad.split_at_mut(t);
                lo.copy_from_slice(rest);
                clear(hi);
                product(prod, q, pad, s, cfg);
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
const fn block(u: &mut [u64], v: &[u64], q: &mut [u64], s: &mut [u64], cfg: Plan) {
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
        fit(high, d, q, s, cfg);
        u[m] = 0;
    } else {
        // Prefix equality. Clamping B^k to B^k-1 leaves D + the next k digits.
        debug_assert!(!less(d, prefix));
        let mut i = 0;
        while i < k {
            q[i] = RADIX - 1;
            i += 1;
        }
        clear(high.split_at_mut(k).1);
        let carry = update::<false>(high.split_at_mut(k + 1).0, d);
        u[m] = carry as u64;
    }
    let signed = u.split_at_mut(m + 1).0;
    subtract_tail(signed, tail, q, s, cfg);
    if signed[m] == RADIX - 1 {
        update::<true>(q, &[1]);
        update::<false>(signed, v);
    }
    debug_assert!(signed[m] == 0);
}

/// Divide a window of m+k limbs by m, k <= m. Split the quotient, including
/// odd widths, with no rounding up to a multiple of the recursion depth.
const fn fit(u: &mut [u64], v: &[u64], q: &mut [u64], s: &mut [u64], cfg: Plan) {
    let k = q.len();
    let m = v.len();
    if k < 8 {
        long(u, v, q);
        return;
    }
    if k <= m / 2 {
        if k >= cfg.small.truncated {
            block(u, v, q, s, cfg);
        } else {
            long(u, v, q);
        }
    } else if k >= cfg.small.recursive {
        let h = k / 2;
        let (q0, q1) = q.split_at_mut(h);
        block(u.split_at_mut(h).1, v, q1, s, cfg);
        block(u.split_at_mut(m + h).0, v, q0, s, cfg);
    } else {
        long(u, v, q);
    }
}

pub(super) const fn divide(
    u: &mut [u64],
    v: &[u64],
    q: &mut [u64],
    s: &mut [u64],
    cfg: Plan,
    prepared: Option<&[u64]>,
) {
    let m = v.len();
    let mut k = q.len() - 1;
    let w = if k < m { k } else { m };
    let threshold = if w <= m / 2 {
        cfg.small.truncated
    } else {
        cfg.small.recursive
    };
    let (inverse, s) = if k >= m && s.len() >= crate::reciprocal_scratch_len(m) {
        if let Some(mu) = prepared {
            (Some(mu), s)
        } else if m >= cfg.newton
            && s.len() >= crate::reciprocal_scratch_len(m).saturating_add(m + 2)
        {
            let (mu, work) = s.split_at_mut(m + 2);
            crate::reciprocal::invert(v, mu, work, cfg);
            (Some(&*mu), work)
        } else {
            (None, s)
        }
    } else {
        (None, s)
    };
    if inverse.is_none() && (w < 8 || w < threshold || s.len() < workspace(w, m, cfg)) {
        long(u, v, q);
        return;
    }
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
        if let Some(mu) = inverse
            && width == m
        {
            crate::reciprocal::barrett(window, v, out, mu, s, cfg);
        } else {
            fit(window, v, out, s, cfg);
        }
        k = i;
    }
}
