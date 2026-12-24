//! Three-prime radix-2 convolution. Each input word is one binary limb.

include!("../convolution.rs");

/// Every u64 is below 5M. The first step removes up to four moduli.
#[inline(always)]
const fn reduce_word<const M: u64>(mut v: u64) -> u64 {
    if v >= 4 * M {
        v -= 4 * M;
    }
    if v >= 2 * M {
        v -= 2 * M;
    }
    red::<M>(v)
}

/// Convolution modulo M with generator G.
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
    window::<M>(out, 0, a, b, x, y, w);
}
