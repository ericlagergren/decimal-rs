// Bind reduce_word, convolution and split to the local backend.
// Prime-specific transform code has a single definition for both bases.
pub(super) use super::super::ntt::LIMIT;
use super::super::ntt::{P, Q, R, mont, pow, red, scaled, sub, table, transform};
use super::split;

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
    while i < a.len() {
        x[i] = reduce_word::<M>(a[i]);
        y[i] = reduce_word::<M>(b[i]);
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

/// Mixed-radix reconstruction folded into the local carry pass.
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

/// Check every prime independently before testing the fused carry pass.
#[test]
fn transform_and_reconstruction() {
    use num_bigint::BigUint;

    fn check<const M: u64, const G: u64>(a: &[u64], b: &[u64]) {
        let mut full = [0; 64];
        let mut short = [0; 16];
        table::<M, G>(&mut full);
        table::<M, G>(&mut short);
        assert_eq!(short, full[..16]);
        let mut expected = [0; 64];
        for (i, &x) in a.iter().enumerate() {
            assert_eq!(reduce_word::<M>(x), x % M);
            for (j, &y) in b.iter().enumerate() {
                let term = x as u128 * y as u128;
                expected[i + j] = ((term + expected[i + j] as u128) % M as u128) as u64;
            }
        }
        let mut out = [0; 64];
        convolution::<M, G>(&mut out, a, b, &mut [u64::MAX; 192], 64);
        assert_eq!(out, expected);
    }

    let mut digit = [0];
    assert!(super::update::<true>(&mut digit, &[1]));
    let max = digit[0];
    let base = BigUint::from(max) + 1u8;
    let value = |x: &[u64]| x.iter().rev().fold(BigUint::ZERO, |a, &b| a * &base + b);
    let mut a = [max; 32];
    let b = [max; 32];
    for (i, m) in [P, Q, R].into_iter().enumerate() {
        for k in 1..=max / m {
            let j = 10 * i + 2 * k as usize;
            a[j] = k * m - 1;
            a[j + 1] = k * m;
        }
    }
    check::<P, 3>(&a, &b);
    check::<Q, 19>(&a, &b);
    check::<R, 3>(&a, &b);
    for x in [&a, &b] {
        let mut z = [max; 64];
        multiply(&mut z, x, &b, &mut [max; 320], 64);
        assert_eq!(value(&z), value(x) * value(&b));
        assert!(z.iter().all(|&d| d <= max));
    }
}
