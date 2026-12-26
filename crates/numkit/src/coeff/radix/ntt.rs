//! Three-prime radix-2 convolution. Each input word is one decimal limb.

use alloc::boxed::Box;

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

/// Three consecutive prime tables. A shorter power-of-two transform
/// reads a prefix of each table, including for cyclic suffix repair.
#[derive(Default)]
pub(super) struct Plan(Box<[u64]>);

impl core::fmt::Debug for Plan {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("Plan")
            .field("length", &(self.0.len() / 3))
            .finish()
    }
}

impl Plan {
    /// Bound retained tables to 768 KiB. Larger products keep the ordinary
    /// single-table schedule without displacing a smaller plan.
    const MAX: usize = 1 << 15;

    /// Generate the three tables once at the largest eligible length.
    fn prepare(&mut self, n: usize) {
        if self.0.len() < 3 * n {
            let mut roots = alloc::vec![0; 3 * n].into_boxed_slice();
            let (p, rest) = roots.split_at_mut(n);
            let (q, r) = rest.split_at_mut(n);
            table::<P, 3>(p);
            table::<Q, 19>(q);
            table::<R, 3>(r);
            self.0 = roots;
        }
    }

    /// Only handle products already selected for the decimal transform.
    /// The output and both spectra remain separate from the root tables.
    pub(super) fn product(
        &mut self,
        z: &mut [u64],
        a: &[u64],
        b: &[u64],
        scratch: &mut super::Scratch,
    ) -> bool {
        if a.len() != b.len() || !super::use_transform(a.len()) {
            return false;
        }
        let n = super::transform_len(a.len());
        if n > Self::MAX {
            return false;
        }
        self.prepare(n);
        let stride = self.0.len() / 3;
        let (p, rest) = self.0.split_at(stride);
        let (q, r) = rest.split_at(stride);
        let s = scratch.words(2 * z.len() + 2 * n);
        let (second, s) = s.split_at_mut(z.len());
        let (third, s) = s.split_at_mut(z.len());
        let (x, y) = s.split_at_mut(n);
        windows::<P, false>(z, a, b, x, y, p);
        windows::<Q, false>(second, a, b, x, y, q);
        windows::<R, false>(third, a, b, x, y, r);
        reconstruct(z, second, third);
        true
    }
}

#[test]
fn planned_prefixes_and_bounds() {
    use alloc::vec;

    use super::{BASE, Scratch, transform_len};

    let mut plan = Plan::default();
    let mut scratch = Scratch::default();
    let mut retained = 0;
    for limbs in [512, 1025, 1281, 1024, 1280, 513, 8192, 10241, 16384] {
        let a = vec![BASE - 1; limbs];
        let mut b = a.clone();
        b[limbs / 2] = 0;
        let mut actual = vec![u64::MAX; 2 * limbs];
        let mut want = actual.clone();
        let n = transform_len(limbs);
        let size = 4 * limbs + 2 * n;
        scratch.words(size + 1).fill(u64::MAX);
        let old = plan.0.as_ptr();
        assert!(plan.product(&mut actual, &a, &b, &mut scratch));
        if n <= retained {
            assert_eq!(plan.0.as_ptr(), old);
        }
        retained = retained.max(n);
        assert_eq!(plan.0.len(), 3 * retained);
        assert_eq!(scratch.0[size], u64::MAX);
        multiply(&mut want, &a, &b, &mut vec![0; size + n], n);
        assert_eq!(actual, want, "width {limbs}");
    }
    // No writes, growth or eviction when the adapter declines a product.
    let old = plan.0.as_ptr();
    let mut out = [7];
    let large = vec![1; Plan::MAX];
    for (a, b) in [
        (&large[..], &large[..]),
        (&large[..512], &large[..513]),
        (&large[..1], &large[..1]),
    ] {
        assert!(!plan.product(&mut out, a, b, &mut scratch));
        assert_eq!(plan.0.as_ptr(), old);
        assert_eq!(out, [7]);
    }
}
