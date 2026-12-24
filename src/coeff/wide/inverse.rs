//! Exact Newton inverse shared by all full Barrett windows in one division.
//! No reciprocal survives the operation. A partial leading block remains
//! with the recursive divider.
use super::{clear, divide::long, extended, len, less, product, update};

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
