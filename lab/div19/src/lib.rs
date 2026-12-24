//! Exact unsigned division with little-endian radix 10^19 digits.
//! No allocation, floating point, architecture-specific intrinsics or unsafe code.
//! Use [div_rem_with_scratch] to enable recursive and truncated division.
//! Use [div_rem] with no workspace for the direct kernel at every size.
#![no_std]
#![forbid(unsafe_code)]
#![deny(missing_docs)]

mod fast;
mod ntt;
mod reciprocal;
pub use reciprocal::{Reciprocal, reciprocal_scratch_len};
mod toom;
mod wide;
pub use fast::{
    DEFAULT, Tuning, div_rem_tuned, div_rem_with_scratch, div_scratch_len, mul_into,
    mul_scratch_len, mul_tuned,
};
pub use wide::{PLAN, Plan, div_rem_with_plan, mul_with_plan};

/// Exclusive upper bound on a digit.
pub const BASE: u64 = 10_000_000_000_000_000_000;
const B: u128 = BASE as u128;

/// Input and output-buffer errors. No buffer is modified on error.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum Error {
    /// A digit was at least 10^19.
    InvalidDigit,
    /// The divisor was zero, including the empty slice.
    ZeroDivisor,
    /// The quotient buffer did not meet the worst-case length for these input lengths.
    ShortQuotient,
    /// Insufficient storage to prepare an explicit reciprocal.
    ShortScratch,
}

const fn len(a: &[u64]) -> usize {
    let mut n = a.len();
    while n > 0 && a[n - 1] == 0 {
        n -= 1;
    }
    n
}

const fn valid(a: &[u64]) -> bool {
    let mut i = 0;
    let mut ok = true;
    while i < a.len() {
        ok &= a[i] < BASE;
        i += 1;
    }
    ok
}

/// Divide by one nonzero digit, writing exactly `u.len()` digits into `q`
/// (zero-filling any extra space) and returning the remainder.
/// The input may have leading zeroes.
///
/// # Errors
/// Rejects a zero divisor, any digit outside the radix, or `q.len() < u.len()`.
pub const fn div_word(u: &[u64], d: u64, q: &mut [u64]) -> Result<u64, Error> {
    if d == 0 {
        return Err(Error::ZeroDivisor);
    }
    if q.len() < u.len() {
        return Err(Error::ShortQuotient);
    }
    if d >= BASE || !valid(u) {
        return Err(Error::InvalidDigit);
    }
    let (out, rest) = q.split_at_mut(u.len());
    let mut i = 0;
    while i < rest.len() {
        rest[i] = 0;
        i += 1;
    }
    Ok(short(u, d, out))
}

/// Return the quotient and remainder lengths. Store the quotient in `q` and replace
/// `u` with the remainder. Both outputs have zeroes beyond their significant digits.
/// Zero has length zero. The inputs may have leading zeroes.
///
/// # Errors
/// Rejects invalid digits, zero divisors and short output buffers. For significant
/// lengths n and m, reserve max(n - m + 1, 0) digits in `q`.
///
/// ```
/// use div19::{BASE, div_rem};
/// let mut u = [1, 0, 1]; // B² + 1
/// let mut q = [0; 2];
/// assert_eq!(div_rem(&mut u, &[1, 1], &mut q), Ok((1, 1)));
/// assert_eq!(q, [BASE-1, 0]);
/// assert_eq!(u, [2, 0, 0]);
/// ```
pub const fn div_rem(u: &mut [u64], v: &[u64], q: &mut [u64]) -> Result<(usize, usize), Error> {
    dispatch(u, v, q, &mut [], PLAN, None)
}

const fn dispatch(
    u: &mut [u64],
    v: &[u64],
    q: &mut [u64],
    scratch: &mut [u64],
    cfg: Plan,
    inverse: Option<&[u64]>,
) -> Result<(usize, usize), Error> {
    let n = len(u);
    let m = len(v);
    if m == 0 {
        return Err(Error::ZeroDivisor);
    }
    let count = (n + 1).saturating_sub(m);
    if q.len() < count {
        return Err(Error::ShortQuotient);
    }
    if !valid(u.split_at(n).0) || !valid(v.split_at(m).0) {
        return Err(Error::InvalidDigit);
    }
    let mut i = count;
    while i < q.len() {
        q[i] = 0;
        i += 1;
    }
    if count == 0 {
        return Ok((0, n));
    }
    let q = q.split_at_mut(count).0;
    if m == 1 {
        let r = short(u.split_at(n).0, v[0], q);
        u[0] = r;
    } else {
        fast::divide(
            u.split_at_mut(n).0,
            v.split_at(m).0,
            q,
            scratch,
            cfg,
            inverse,
        );
    }
    i = m;
    while i < n {
        u[i] = 0;
        i += 1;
    }
    Ok((len(q), len(u.split_at(m).0)))
}

#[inline(always)]
const fn mul(x: u64, y: u64) -> u128 {
    x as u128 * y as u128
}

/// Low word of floor((2^128 - 1)/d), for d >= 2^63.
#[inline(always)]
const fn inverse(d: u64) -> u64 {
    ((u128::MAX - ((d as u128) << 64)) / d as u128) as u64
}

/// Möller and Granlund, Algorithm 4. x < 2^64 d.
#[inline(always)]
const fn divide(x: u128, d: u64, inv: u64) -> (u64, u64) {
    let a = x.wrapping_add(mul((x >> 64) as u64, inv));
    let mut q = ((a >> 64) as u64).wrapping_add(1);
    let mut r = (x as u64).wrapping_sub(q.wrapping_mul(d));
    let over = r > a as u64;
    q = q.wrapping_sub(over as u64);
    r = if over { r.wrapping_add(d) } else { r };
    if r >= d {
        (q.wrapping_add(1), r - d)
    } else {
        (q, r)
    }
}

/// For p < B² the second reciprocal correction is impossible at this radix.
#[inline(always)]
const fn split(p: u128) -> (u64, u64) {
    debug_assert!(p < B * B);
    let a = p + mul((p >> 64) as u64, inverse(BASE));
    let q = (a >> 64) as u64 + 1;
    let r = (p as u64).wrapping_sub(q.wrapping_mul(BASE));
    let over = r > a as u64;
    (q - over as u64, if over { r.wrapping_add(BASE) } else { r })
}

const fn short(u: &[u64], d: u64, q: &mut [u64]) -> u64 {
    let mut i = u.len();
    let mut r;
    if d == 1 {
        while i != 0 {
            i -= 1;
            q[i] = u[i];
        }
        return 0;
    }
    if i <= 3 {
        if i == 0 {
            return 0;
        }
        i -= 1;
        q[i] = u[i] / d;
        r = u[i] % d;
        while i != 0 {
            i -= 1;
            let x = mul(r, BASE) + u[i] as u128;
            q[i] = (x / d as u128) as u64;
            r = (x % d as u128) as u64;
        }
        return r;
    }
    // Approximate W*(r*B + a)/d from below, with less than W absolute error.
    r = 0u64;
    let scale = (B << 64) / d as u128;
    let unit = (2u128 << 64) / d as u128;
    while i != 0 {
        i -= 1;
        let a = u[i];
        let z = (r as u128) * scale + ((a as u128 * unit) >> 1);
        let t = (z >> 64) as u64 + 1;
        let rem = r
            .wrapping_mul(BASE)
            .wrapping_add(a)
            .wrapping_sub(t.wrapping_mul(d));
        let over = rem > z as u64;
        q[i] = t - over as u64;
        r = if over { rem.wrapping_add(d) } else { rem };
    }
    r
}

/// Divide X*B + digit by the two-digit prefix D. X <= D.
/// Saturate the quotient at B-1, retaining the corresponding residual.
#[inline(always)]
const fn estimate(x: u128, digit: u64, prefix: u128, k: u32, d: u64, inv: u64) -> (u64, u128) {
    let t = mul(x as u64, BASE) + digit as u128;
    let h = mul((x >> 64) as u64, BASE) + (t >> 64);
    let shifted = (h << (64 - k)) | (((t as u64) >> k) as u128);
    let mut q = divide(shifted, d, inv).0;
    if q >= BASE {
        q = BASE - 1;
    }
    // The signed error fits in 128 bits even though the original product may not.
    let low = (t as u64 as u128) | (h << 64);
    let mut r = low.wrapping_sub(prefix.wrapping_mul(q as u128));
    while (r as i128) < 0 {
        q -= 1;
        r = r.wrapping_add(prefix);
    }
    (q, r)
}

/// Subtract digit*v from u, returning the outgoing base-B borrow.
#[inline(always)]
const fn submul(u: &mut [u64], v: &[u64], digit: u64) -> u64 {
    let mut carry = 0;
    let mut i = 0;
    while i < v.len() {
        // Split the product independently of the previous borrow.
        let (hi, lo) = split(mul(digit, v[i]) + (BASE - 1 - u[i]) as u128);
        let (z, borrow) = (BASE - 1 - lo).overflowing_sub(carry);
        u[i] = if borrow { z.wrapping_add(BASE) } else { z };
        carry = hi + borrow as u64;
        i += 1;
    }
    carry
}

#[cold]
const fn add_back(u: &mut [u64], v: &[u64]) -> u128 {
    let mut i = 0;
    let mut carry = 0;
    while i < v.len() {
        let t = u[i] as u128 + v[i] as u128 + carry;
        carry = (t >= B) as u128;
        u[i] = (t - carry * B) as u64;
        i += 1;
    }
    carry
}

const fn long(u: &mut [u64], v: &[u64], q: &mut [u64]) {
    let l = v.len() - 2;
    let prefix = mul(v[l + 1], BASE) + v[l] as u128;
    // D in [B,B²) has 64..127 bits, so k is in 0..=63.
    let k = 64 - prefix.leading_zeros();
    let d = (prefix >> k) as u64;
    let inv = inverse(d);
    let tail = v.split_at(l).0;
    // Keep the top two remainder limbs packed across iterations.
    let mut x = if u.len() == v.len() + q.len() {
        // A recursive window carries a leading pair already below or equal to D.
        mul(u[u.len() - 1], BASE) + u[u.len() - 2] as u128
    } else {
        u[u.len() - 1] as u128
    };
    let mut j = q.len();
    while j != 0 {
        j -= 1;
        let (mut digit, mut r) = estimate(x, u[j + l], prefix, k, d, inv);
        if l != 0 && digit != 0 {
            let window = u.split_at_mut(j).1.split_at_mut(l).0;
            let c = submul(window, tail, digit) as u128;
            if r < c {
                digit -= 1;
                r += prefix + add_back(window, tail);
            }
            r -= c;
        }
        q[j] = digit;
        x = r;
        debug_assert!(x <= prefix);
    }
    (u[l + 1], u[l]) = split(x);
}

#[cfg(test)]
mod tests {
    use super::{B, BASE, divide, estimate, inverse, split};

    #[test]
    fn reciprocal_boundaries() {
        for d in [
            1 << 63,
            (1 << 63) + 1,
            BASE - 1,
            BASE,
            BASE + 1,
            u64::MAX - 1,
            u64::MAX,
        ] {
            for q in [0, 1, 2, BASE - 1, u64::MAX - 1, u64::MAX] {
                for r in [0, 1, d / 2, d - 2, d - 1] {
                    let p = (d as u128) * (q as u128) + r as u128;
                    assert_eq!(divide(p, d, inverse(d)), (q, r));
                    if p < B * B {
                        assert_eq!(split(p), ((p / B) as u64, (p % B) as u64));
                    }
                }
            }
        }
    }

    #[test]
    fn two_decrements() {
        let d = 1u64 << 63;
        let k = 63;
        let prefix = ((d as u128) << k) + (1u128 << k) - 1;
        // N = (B-2)*prefix - 1. True digit B-3, initial estimate B-1.
        let x = prefix - (2 * prefix + 1).div_ceil(B);
        let y = ((B - (2 * prefix + 1) % B) % B) as u64;
        assert_eq!(
            estimate(x, y, prefix, k, d, inverse(d)),
            (BASE - 3, prefix - 1)
        );
    }
}
