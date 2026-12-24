//! Three-prime radix-2 convolution. Each input word is one decimal limb.

include!("../convolution.rs");

/// Decimal limbs are below 3P, so two subtractions suffice.
#[inline(always)]
const fn reduce_word<const M: u64>(v: u64) -> u64 {
    red::<M>(red::<M>(v))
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
