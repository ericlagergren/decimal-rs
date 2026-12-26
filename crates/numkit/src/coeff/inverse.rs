// Exact Newton inverse shared by all full Barrett windows in one division.
// No reciprocal survives the operation. A partial leading block remains
// with the recursive divider.
// Each backend includes this module under its own namespace. Imports bind
// to that backend at compile time, including calls made during const evaluation.
use super::{clear, extended, fit, len, less, long, product, update, use_inverse};

/// Reserve the reciprocal and the larger of the two working sets.
/// The refinement holds two 2m+2 temporaries plus at most 16m product
/// words. A Barrett step uses 2m+3 temporary words plus the product.
pub(super) const fn space(m: usize) -> usize {
    (m + 2) + (20 * m + 4)
}

/// One Newton refinement from the exact h-limb prefix inverse. Write
/// E=B^(n+h)-d*seed. The result before adjustment is
/// seed*B^(n-h)+floor(seed*E/B^(2h)). Its error is nonnegative and < 1
/// before flooring. The extra digit in mu accommodates d=B^(n-1).
pub(super) const fn invert(d: &[u64], mu: &mut [u64], s: &mut [u64]) {
    let n = d.len();
    if n <= 24 {
        let top = s.split_at_mut(2 * n + 1).0;
        clear(top);
        top[2 * n] = 1;
        long(top, d, mu);
        return;
    }
    let h = n.div_ceil(2) + 2;
    clear(mu);
    invert(d.split_at(n - h).1, mu.split_at_mut(h + 2).0, s);
    let (error, s) = s.split_at_mut(2 * n + 2);
    let (corr, s) = s.split_at_mut(2 * n + 2);
    product(error.split_at_mut(2 * n).0, d, mu.split_at(n).0, s);
    clear(error.split_at_mut(2 * n).1);
    clear(corr);
    corr[n + h] = 1;
    let negative = less(corr, error);
    if negative {
        update::<true>(error, corr);
    } else {
        update::<true>(corr, error);
        error.copy_from_slice(corr);
    }
    debug_assert!(len(error) <= n + 1);
    extended(corr, mu.split_at(n).0, error.split_at(n + 1).0, n, s);
    let mut i = h + 2;
    while i > 0 {
        i -= 1;
        mu[n - h + i] = mu[i];
    }
    clear(mu.split_at_mut(n - h).0);
    let (fraction, whole) = corr.split_at(2 * h);
    if negative {
        update::<true>(mu, whole);
        if len(fraction) != 0 {
            update::<true>(mu, &[1]);
        }
    } else {
        update::<false>(mu, whole);
    }
    // Compare d*(mu+1) with B^(2n) to finish the exact floor.
    extended(corr, d, mu, n, s);
    update::<false>(corr, d);
    if corr[2 * n] == 0 || (corr[2 * n] == 1 && len(corr.split_at(2 * n).0) == 0) {
        update::<false>(mu, &[1]);
    }
}

/// A<d*B^n. The high product gives q-2 <= estimate <= q.
pub(super) const fn barrett(u: &mut [u64], d: &[u64], q: &mut [u64], mu: &[u64], s: &mut [u64]) {
    let n = d.len();
    let (prod, s) = s.split_at_mut(2 * n + 3);
    extended(prod, u.split_at(n - 1).1, mu, n, s);
    q.copy_from_slice(prod.split_at(n + 1).1.split_at(n).0);
    let prod = prod.split_at_mut(2 * n).0;
    product(prod, d, q, s);
    let borrow = update::<true>(u, prod);
    debug_assert!(!borrow);
    let (lo, hi) = u.split_at_mut(n);
    let mut i = 0;
    while i < 2 && (hi[0] != 0 || !less(lo, d)) {
        let borrow = update::<true>(lo, d);
        hi[0] -= borrow as u64;
        let overflow = update::<false>(q, &[1]);
        debug_assert!(!overflow);
        i += 1;
    }
    debug_assert!(len(hi) == 0 && less(lo, d));
}

/// Produce the leading word and consume partial and full quotient windows.
pub(super) const fn blocks(u: &mut [u64], v: &[u64], q: &mut [u64], s: &mut [u64]) {
    let m = v.len();
    let mut k = q.len() - 1;
    let (mu, s) = if use_inverse(u.len(), m) {
        let (mu, t) = s.split_at_mut(m + 2);
        invert(v, mu, t);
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
            barrett(window, v, out, mu, s);
        } else {
            fit(window, v, out, s);
        }
        k = i;
    }
}

/// An exact multiple whose high-product estimate misses by two in both
/// radices. For odd n, take S=B^(n-1), C=B^n, t=B^((n-3)/2), d=S+t.
/// Then C² mod d = S since B²t²=S. Dropping the low n-1 dividend
/// digits loses another S-t. Both corrections must actually execute.
#[test]
fn two_corrections() {
    use alloc::vec;
    use num_bigint::BigUint;

    let mut digit = [0];
    assert!(update::<true>(&mut digit, &[1]));
    let max = digit[0];
    let base = BigUint::from(max) + 1u8;
    let value = |x: &[u64]| x.iter().rev().fold(BigUint::ZERO, |a, &b| a * &base + b);
    for n in [23, 25, 49] {
        let i = (n - 3) / 2;
        let mut d = vec![0; n];
        d[n - 1] = 1;
        d[i] = 1;
        let mut work = vec![max; space(n) + 2];
        let (mu, s) = work[1..=space(n)].split_at_mut(n + 2);
        invert(&d, mu, s);
        let divisor = value(&d);
        let c = base.pow(n as u32);
        let scale = &c / &base;
        assert_eq!(value(mu), (&c * &c) / &divisor);
        // d*(C-1) = (d-1)*C + (C-d).
        let mut u = vec![0; 2 * n];
        u[i..n].fill(max);
        u[n - 1] -= 1;
        u[n..n + i].fill(max);
        u[2 * n - 1] = 1;
        let a = value(&u);
        assert_eq!(a, &divisor * (&c - 1u8));
        let estimate = (a / scale * value(mu)) / (&c * &base);
        assert_eq!(estimate, &c - 3u8);
        let mut q = vec![0; n];
        barrett(&mut u, &d, &mut q, mu, s);
        assert_eq!(q, vec![max; n]);
        assert_eq!(u, vec![0; 2 * n]);
        assert_eq!((work[0], work[space(n) + 1]), (max, max));
    }
}
