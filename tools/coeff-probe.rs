// Appended to both backend modules only in the disposable benchmark checkouts.
// The published library has no hooks and the slice kernels stay private.
#[doc(hidden)]
pub mod bench {
    #[inline(never)]
    pub fn invert(d: &[u64], mu: &mut [u64], scratch: &mut [u64]) {
        super::inverse::invert(d, mu, scratch);
    }

    #[inline(never)]
    pub fn window(u: &mut [u64], d: &[u64], q: &mut [u64], mu: &[u64], scratch: &mut [u64]) {
        super::inverse::barrett(u, d, q, mu, scratch);
    }

    #[inline(never)]
    pub fn product(z: &mut [u64], a: &[u64], b: &[u64], scratch: &mut [u64]) {
        super::product(z, a, b, scratch);
    }
}
