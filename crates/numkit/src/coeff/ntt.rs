//! Prime arithmetic and radix-2 transform stages shared by both bases.
//! All three primes are 1 modulo 2^32, with P < Q < R < 2^62.
#![expect(
    clippy::indexing_slicing,
    reason = "each butterfly uses disjoint half-rows and a stage-sized root slice"
)]

/// Smallest transform prime, with generator 3.
pub(super) const P: u64 = 4_611_685_606_110_527_489;
/// Middle transform prime, with generator 19.
pub(super) const Q: u64 = 4_611_685_692_009_873_409;
/// Largest transform prime, with generator 3.
pub(super) const R: u64 = 4_611_685_941_117_976_577;
/// Maximum factor length certified for the transform.
pub(super) const LIMIT: usize = 1 << 26;

/// Power modulo p.
pub(super) const fn pow(mut x: u64, mut k: u64, p: u64) -> u64 {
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
pub(super) const fn scaled(x: u64, p: u64) -> u64 {
    (((x as u128) << 64) % p as u128) as u64
}
#[inline(always)]
/// Subtract one modulus if needed.
pub(super) const fn red<const M: u64>(x: u64) -> u64 {
    if x >= M { x - M } else { x }
}
#[inline(always)]
/// Difference of two canonical residues.
pub(super) const fn sub<const M: u64>(x: u64, y: u64) -> u64 {
    let (z, c) = x.overflowing_sub(y);
    if c { z.wrapping_add(M) } else { z }
}
/// Montgomery product. (M-2)*M = -1 mod 2^64 for these moduli.
/// t + m*M < M^2 + 2^64 M < 2^128.
#[inline(always)]
pub(super) const fn mont<const M: u64>(x: u64, y: u64) -> u64 {
    let t = x as u128 * y as u128;
    let m = (t as u64).wrapping_mul(M - 2);
    red::<M>(((t + m as u128 * M as u128) >> 64) as u64)
}

/// Table[h..2h] stores the Montgomery-scaled powers of the order-2h root.
pub(super) const fn table<const M: u64, const G: u64>(w: &mut [u64]) {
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

/// At h = 1 the only twiddle is Montgomery one. Both directions
/// reduce to the same independent sums and differences.
const fn pairs<const M: u64>(a: &mut [u64]) {
    let (rows, rest) = a.as_chunks_mut::<2>();
    debug_assert!(rest.is_empty());
    let mut i = 0;
    while i < rows.len() {
        let [x, y] = rows[i];
        rows[i] = [red::<M>(x + y), sub::<M>(x, y)];
        i += 1;
    }
}

/// DIF forward and DIT backward share roots. The latter computes the
/// positive-exponent transform, so the final read negates the index.
pub(super) const fn transform<const M: u64, const BACK: bool>(a: &mut [u64], w: &[u64]) {
    let n = a.len();
    if n < 2 {
        return;
    }
    if BACK {
        pairs::<M>(a);
    }
    let mut h = if BACK { 2 } else { n / 2 };
    while h > 1 && h < n {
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
    if !BACK {
        pairs::<M>(a);
    }
}

/// At length two the entire transform is the unit-twiddle stage.
/// Compare both directions with the original Montgomery butterflies.
#[test]
fn unit_twiddle() {
    fn check<const M: u64>() {
        let one = scaled(1, M);
        for x in [0, 1, M / 2, M - 1] {
            for y in [0, 1, M / 2, M - 1] {
                let mut forward = [x, y];
                let mut backward = forward;
                transform::<M, false>(&mut forward, &[0, one]);
                transform::<M, true>(&mut backward, &[0, one]);
                let v = mont::<M>(y, one);
                assert_eq!(forward, [red::<M>(x + y), mont::<M>(sub::<M>(x, y), one)]);
                assert_eq!(backward, [red::<M>(x + v), sub::<M>(x, v)]);
            }
        }
    }
    check::<P>();
    check::<Q>();
    check::<R>();
}
