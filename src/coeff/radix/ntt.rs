//! Three-prime radix-2 convolution. Each input word is one decimal limb.
//! All three primes are 1 modulo 2^32, with P < Q < R < 2^62.
use super::split;
/// Smallest transform prime, with generator 3.
const P: u64 = 4_611_685_606_110_527_489;
/// Middle transform prime, with generator 19.
const Q: u64 = 4_611_685_692_009_873_409;
/// Largest transform prime, with generator 3.
const R: u64 = 4_611_685_941_117_976_577;
/// Maximum factor length certified for the transform.
pub(super) const LIMIT: usize = 1 << 26;

/// Power modulo p.
const fn pow(mut x: u64, mut k: u64, p: u64) -> u64 {
    let mut y = 1;
    while k > 0 {
        if k & 1 != 0 {
            y = (y as u128 * x as u128 % p as u128) as u64;
        }
        x = (x as u128 * x as u128 % p as u128) as u64;
        k >>= 1;
    }
    y
}
/// Convert to Montgomery form.
const fn scaled(x: u64, p: u64) -> u64 {
    (((x as u128) << 64) % p as u128) as u64
}
#[inline(always)]
/// Subtract one modulus if needed.
const fn red<const M: u64>(x: u64) -> u64 {
    if x >= M { x - M } else { x }
}
#[inline(always)]
/// Difference of two canonical residues.
const fn sub<const M: u64>(x: u64, y: u64) -> u64 {
    let (z, c) = x.overflowing_sub(y);
    if c { z.wrapping_add(M) } else { z }
}
/// Montgomery product. (M-2)*M = -1 mod 2^64 for these moduli.
/// t + m*M < M^2 + 2^64 M < 2^128.
#[inline(always)]
const fn mont<const M: u64>(x: u64, y: u64) -> u64 {
    let t = x as u128 * y as u128;
    let m = (t as u64).wrapping_mul(M - 2);
    red::<M>(((t + m as u128 * M as u128) >> 64) as u64)
}

/// Table[h..2h] stores the Montgomery-scaled powers of the order-2h root.
const fn table<const M: u64, const G: u64>(w: &mut [u64]) {
    let n = w.len();
    let mut h = n / 2;
    let root = scaled(pow(G, (M - 1) / n as u64, M), M);
    w[h] = const { scaled(1, M) };
    let mut i = 1;
    while i < h {
        w[h + i] = mont::<M>(w[h + i - 1], root);
        i += 1;
    }
    while h > 1 {
        h /= 2;
        i = 0;
        while i < h {
            w[h + i] = w[2 * h + 2 * i];
            i += 1;
        }
    }
}
/// DIF forward and DIT backward share roots. The latter computes the
/// positive-exponent transform, so the final read negates the index.
const fn transform<const M: u64, const BACK: bool>(a: &mut [u64], w: &[u64]) {
    let n = a.len();
    let mut h = if BACK { 1 } else { n / 2 };
    while h != 0 && h < n {
        let roots = w.split_at(h).1.split_at(h).0;
        let mut j = 0;
        while j < n {
            let row = a.split_at_mut(j).1.split_at_mut(2 * h).0;
            let (lo, hi) = row.split_at_mut(h);
            let mut i = 0;
            while i < h {
                let x = lo[i];
                let y = if BACK {
                    mont::<M>(hi[i], roots[i])
                } else {
                    hi[i]
                };
                lo[i] = red::<M>(x + y);
                let d = sub::<M>(x, y);
                hi[i] = if BACK { d } else { mont::<M>(d, roots[i]) };
                i += 1;
            }
            j += 2 * h;
        }
        if BACK {
            h *= 2;
        } else {
            h /= 2;
        }
    }
}

/// Compute a slice of the cyclic product, starting at coefficient `first`.
/// The prefix of a larger root table is the table for the shorter length.
const fn window<const M: u64>(
    out: &mut [u64],
    first: usize,
    a: &[u64],
    b: &[u64],
    x: &mut [u64],
    y: &mut [u64],
    w: &[u64],
) {
    let n = x.len();
    let mut i = 0;
    // Every decimal digit is below 3P.
    while i < a.len() {
        x[i] = red::<M>(red::<M>(a[i]));
        y[i] = red::<M>(red::<M>(b[i]));
        i += 1;
    }
    while i < n {
        x[i] = 0;
        y[i] = 0;
        i += 1;
    }
    transform::<M, false>(x, w);
    transform::<M, false>(y, w);
    i = 0;
    while i < n {
        x[i] = mont::<M>(x[i], y[i]);
        i += 1;
    }
    transform::<M, true>(x, w);
    // x holds N times the coefficients divided by 2^64. Multiplying by
    // 2^128/N in Montgomery form removes both factors at once.
    let factor = ((1u128 << (128 - n.trailing_zeros())) % M as u128) as u64;
    i = 0;
    while i < out.len() {
        out[i] = mont::<M>(x[(first + i).wrapping_neg() & (n - 1)], factor);
        i += 1;
    }
}

/// For a product with n+h output words, the first h cyclic coefficients
/// contain one extra term C[n+i]. Only the top h words of each factor
/// can contribute there. Recover that high window before CRT and carries.
const fn convolution<const M: u64, const G: u64>(
    out: &mut [u64],
    a: &[u64],
    b: &[u64],
    s: &mut [u64],
    n: usize,
) {
    let (x, s) = s.split_at_mut(n);
    let (y, s) = s.split_at_mut(n);
    let w = s.split_at_mut(n).0;
    table::<M, G>(w);
    if out.len() <= n {
        window::<M>(out, 0, a, b, x, y, w);
        return;
    }
    let (low, high) = out.split_at_mut(n);
    window::<M>(low, 0, a, b, x, y, w);
    let h = high.len();
    let t = (2 * h).next_power_of_two();
    debug_assert!(t <= n / 2);
    window::<M>(
        high,
        h,
        a.split_at(a.len() - h).1,
        b.split_at(b.len() - h).1,
        x.split_at_mut(t).0,
        y.split_at_mut(t).0,
        w,
    );
    let mut i = 0;
    while i < h {
        low[i] = sub::<M>(low[i], high[i]);
        i += 1;
    }
}

/// Mixed-radix reconstruction folded into the decimal carry pass.
/// The coefficient is a + P*(t + Q*u), never materialized as a 192-bit integer.
const fn reconstruct(z: &mut [u64], b: &[u64], c: &[u64]) {
    /// Scaled inverse of P modulo Q.
    const IP: u64 = scaled(pow(P, Q - 2, Q), Q);
    /// Scaled inverse of PQ modulo R.
    const IPQ: u64 = scaled(pow((P as u128 * Q as u128 % R as u128) as u64, R - 2, R), R);
    /// Scaled P modulo R.
    const PM: u64 = scaled(P, R);
    let mut hi = 0u64;
    let mut lo = 0u64;
    let mut i = 0;
    while i < z.len() {
        let a = z[i];
        let t = mont::<Q>(sub::<Q>(b[i], a), IP);
        let u = mont::<R>(sub::<R>(sub::<R>(c[i], a), mont::<R>(t, PM)), IPQ);
        let (h, l) = split(Q as u128 * u as u128 + t as u128);
        let (carry, digit) = split(P as u128 * l as u128 + a as u128 + lo as u128);
        z[i] = digit;
        (hi, lo) = split(P as u128 * h as u128 + hi as u128 + carry as u128);
        i += 1;
    }
    debug_assert!(hi == 0 && lo == 0);
}

/// Compute the three residues and reconstruct a double-width product.
pub(super) const fn multiply(z: &mut [u64], a: &[u64], b: &[u64], s: &mut [u64], n: usize) {
    let (second, s) = s.split_at_mut(z.len());
    let (third, s) = s.split_at_mut(z.len());
    convolution::<P, 3>(z, a, b, s, n);
    convolution::<Q, 19>(second, a, b, s, n);
    convolution::<R, 3>(third, a, b, s, n);
    reconstruct(z, second, third);
}
