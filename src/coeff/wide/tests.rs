//! Compare the slice kernels and the public path against num-bigint.
use alloc::{vec, vec::Vec};

use super::{integer, multiply, product, space};
use crate::{BigUint, Context, Decimal};

/// Dense inputs with a reproducible sequence of high bits.
fn words(n: usize, seed: &mut u64) -> Vec<u64> {
    (0..n)
        .map(|_| {
            *seed ^= *seed << 13;
            *seed ^= *seed >> 7;
            *seed ^= *seed << 17;
            *seed
        })
        .collect()
}

/// Check every limb, including the high padding and scratch canaries.
fn check(a: &[u64], b: &[u64]) {
    let mut out = vec![1; 2 * a.len()];
    let mut tmp = vec![u64::MAX; space(a.len()) + 2];
    product(&mut out, a, b, &mut tmp[1..=space(a.len())]);
    assert_eq!(integer(&out), integer(a) * integer(b));
    assert_eq!(tmp[0], u64::MAX);
    assert_eq!(tmp.last(), Some(&u64::MAX));
}

#[test]
fn split_sign_carries_and_transform_boundaries() {
    let mut seed = 1275211;
    for n in [
        31, 32, 33, 127, 128, 191, 192, 193, 194, 512, 777, 4095, 4096, 4097, 4100, 4101, 5120,
        8193,
    ] {
        let mut a = words(n, &mut seed);
        let b = words(n, &mut seed);
        check(&a, &b);
        a.fill(u64::MAX);
        check(&a, &a);
        if (192..=777).contains(&n) {
            let h = n.div_ceil(3);
            a.fill(0);
            a[h..2 * h].fill(u64::MAX);
            check(&a, &vec![u64::MAX; n]);
        }
    }
}

#[test]
fn exact_decimal_product_preserves_exponent_and_sign() {
    let mut seed = 6325212;
    for (m, n) in [
        (128, 121),
        (192, 193),
        (4096, 3999),
        (4097, 4097),
        (5120, 5120),
        (6144, 6144),
    ] {
        let a = integer(&words(m, &mut seed));
        let b = integer(&words(n, &mut seed));
        let mut cx = Context::new(20 * (m + n)).unwrap();
        let x = Decimal::from_parts(true, a.clone(), -37).unwrap();
        let y = Decimal::from_parts(false, b.clone(), 16).unwrap();
        let z = cx.mul(&x, &y);
        assert!(cx.status().is_empty() && z.is_sign_negative());
        assert_eq!(z.exponent(), -21);
        assert_eq!(z.coefficient(), &a * &b);
        let shifted = &a << 64usize;
        assert_eq!(multiply(&shifted, &b), shifted * &b);
    }
}

/// Exercise a Toom split at compile time.
const CONST_PRODUCT: u64 = {
    let mut out = [0; 384];
    product(&mut out, &[u64::MAX; 192], &[u64::MAX; 192], &mut [0; 1536]);
    out[192]
};

#[test]
fn const_product() {
    assert_eq!(CONST_PRODUCT, u64::MAX - 1);
    assert_eq!(integer(&[u64::MAX, u64::MAX]), BigUint::from(u128::MAX));
}

#[test]
fn public_dispatch_keeps_the_first_padding_gap_on_x86() {
    assert!(super::eligible(4096) && super::eligible(4100) && super::eligible(6144));
    for n in [128, 1536, 3072, 4101, 5120] {
        assert_eq!(super::eligible(n), cfg!(target_arch = "aarch64"));
    }
    assert!(!super::eligible(127));
    assert!(!super::eligible((1 << 26) + 1));
}
