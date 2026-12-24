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
const fn windows<const M: u64, const SQUARE: bool>(
    out: &mut [u64],
    a: &[u64],
    b: &[u64],
    x: &mut [u64],
    y: &mut [u64],
    w: &[u64],
) {
    let n = x.len();
    if out.len() <= n {
        window::<M, SQUARE>(out, 0, a, b, x, y, w);
        return;
    }
    let (low, high) = out.split_at_mut(n);
    window::<M, SQUARE>(low, 0, a, b, x, y, w);
    let h = high.len();
    let t = (2 * h).next_power_of_two();
    debug_assert!(t <= n / 2);
    window::<M, SQUARE>(
        high,
        h,
        a.split_at(a.len() - h).1,
        b.split_at(b.len() - h).1,
        x.split_at_mut(t).0,
        if SQUARE { y } else { y.split_at_mut(t).0 },
        w,
    );
    let mut i = 0;
    while i < h {
        low[i] = sub::<M>(low[i], high[i]);
        i += 1;
    }
}
