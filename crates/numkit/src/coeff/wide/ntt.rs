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

/// The binary backend always uses a full linear convolution.
const fn windows<const M: u64, const SQUARE: bool>(
    out: &mut [u64],
    a: &[u64],
    b: &[u64],
    x: &mut [u64],
    y: &mut [u64],
    w: &[u64],
) {
    window::<M, SQUARE>(out, 0, a, b, x, y, w);
}
