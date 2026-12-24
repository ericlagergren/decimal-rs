//! Newton inversion and blockwise Barrett division for unscaled divisors.
use crate::{
    Error, Plan,
    fast::{clear, less, update},
    split,
    wide::product,
};

/// Caller-backed exact reciprocal for repeated division by one divisor.
/// The divisor and the first n+2 words of storage stay borrowed. The temporary
/// workspace can be reused immediately after construction.
#[derive(Debug)]
pub struct Reciprocal<'a> {
    d: &'a [u64],
    mu: &'a [u64],
    plan: Plan,
}

/// Temporary u64s for building or using a reciprocal of an n-limb divisor.
/// An additional n+2 words hold the persistent reciprocal. Saturates on overflow.
pub const fn reciprocal_scratch_len(n: usize) -> usize {
    n.saturating_mul(20).saturating_add(4)
}

impl<'a> Reciprocal<'a> {
    /// Prepare floor(B^(2n) / d), with n the significant divisor length.
    ///
    /// # Errors
    /// Rejects a zero or invalid divisor, storage shorter than n+2 words or
    /// temporary space shorter than [reciprocal_scratch_len].
    pub const fn new(
        d: &'a [u64],
        storage: &'a mut [u64],
        s: &mut [u64],
        plan: Plan,
    ) -> Result<Self, Error> {
        let n = crate::len(d);
        if n == 0 {
            return Err(Error::ZeroDivisor);
        }
        if !crate::valid(d) {
            return Err(Error::InvalidDigit);
        }
        if storage.len() < n + 2 || s.len() < reciprocal_scratch_len(n) {
            return Err(Error::ShortScratch);
        }
        let d = d.split_at(n).0;
        let mu = storage.split_at_mut(n + 2).0;
        invert(d, mu, s, plan);
        Ok(Self { d, mu, plan })
    }

    /// The exact reciprocal, little-endian with n+2 limbs including high zeros.
    pub const fn digits(&self) -> &[u64] {
        self.mu
    }

    /// As [crate::div_rem_with_scratch], reusing the inverse for full windows.
    /// Smaller windows and insufficient scratch use recursive or direct division.
    ///
    /// # Errors
    /// Rejects invalid dividend digits or a short quotient.
    pub const fn div_rem(
        &self,
        u: &mut [u64],
        q: &mut [u64],
        s: &mut [u64],
    ) -> Result<(usize, usize), Error> {
        crate::dispatch(u, self.d, q, s, self.plan, Some(self.mu))
    }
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
pub(super) const fn extended(
    out: &mut [u64],
    x: &[u64],
    y: &[u64],
    n: usize,
    s: &mut [u64],
    plan: Plan,
) {
    let (lo, hi) = out.split_at_mut(2 * n);
    let a = x.split_at(n).0;
    product(lo, a, y.split_at(n).0, s, plan);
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

/// One Newton refinement from the exact h-limb prefix inverse. Write
/// E=B^(n+h)-d*seed. The result before adjustment is
/// seed*B^(n-h)+floor(seed*E/B^(2h)). Its error is nonnegative and < 1
/// before flooring. The extra digit in mu accommodates d=B^(n-1).
pub(super) const fn invert(d: &[u64], mu: &mut [u64], s: &mut [u64], p: Plan) {
    let n = d.len();
    if n <= 24 {
        let top = s.split_at_mut(2 * n + 1).0;
        clear(top);
        top[2 * n] = 1;
        if n == 1 {
            crate::short(top, d[0], mu);
        } else {
            crate::long(top, d, mu);
        }
        return;
    }
    let h = n.div_ceil(2) + 2;
    clear(mu);
    invert(d.split_at(n - h).1, mu.split_at_mut(h + 2).0, s, p);
    let (error, s) = s.split_at_mut(2 * n + 2);
    let (corr, s) = s.split_at_mut(2 * n + 2);
    product(error.split_at_mut(2 * n).0, d, mu.split_at(n).0, s, p);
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
    let magnitude = error;
    debug_assert!(crate::len(magnitude) <= n + 1);
    extended(corr, mu.split_at(n).0, magnitude.split_at(n + 1).0, n, s, p);
    let mut i = h + 2;
    while i > 0 {
        i -= 1;
        mu[n - h + i] = mu[i];
    }
    clear(mu.split_at_mut(n - h).0);
    let (fraction, whole) = corr.split_at(2 * h);
    if negative {
        update::<true>(mu, whole);
        if crate::len(fraction) != 0 {
            update::<true>(mu, &[1]);
        }
    } else {
        update::<false>(mu, whole);
    }
    // Compare d*(mu+1) with B^(2n) to finish the exact floor.
    extended(corr, d, mu, n, s, p);
    update::<false>(corr, d);
    if corr[2 * n] == 0 || (corr[2 * n] == 1 && crate::len(corr.split_at(2 * n).0) == 0) {
        update::<false>(mu, &[1]);
    }
}

/// A<d*B^n. The high product gives q-2 <= estimate <= q.
pub(super) const fn barrett(
    u: &mut [u64],
    d: &[u64],
    q: &mut [u64],
    mu: &[u64],
    s: &mut [u64],
    p: Plan,
) {
    let n = d.len();
    let (prod, s) = s.split_at_mut(2 * n + 3);
    extended(prod, u.split_at(n - 1).1, mu, n, s, p);
    q.copy_from_slice(prod.split_at(n + 1).1.split_at(n).0);
    let prod = prod.split_at_mut(2 * n).0;
    product(prod, d, q, s, p);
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
    debug_assert!(crate::len(hi) == 0 && less(lo, d));
}
