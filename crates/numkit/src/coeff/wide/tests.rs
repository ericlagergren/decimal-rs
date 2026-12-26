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

#[test]
fn truncated_and_recursive_match_biguint() {
    use num_integer::Integer;
    let mut seed = 0x7323f8;
    for (m, k) in [
        (127, 64),
        (128, 63),
        (128, 64),
        (128, 65),
        (128, 95),
        (128, 96),
        (131, 131),
        (192, 96),
        (193, 97),
        (193, 192),
        (257, 258),
        (512, 64),
        (512, 470),
        (768, 680),
        (1024, 749),
        (1024, 992),
        (513, 128),
        (513, 1027),
        (1025, 1025),
    ] {
        let mut d = words(m, &mut seed);
        for high in [1, 2, 1 << 31, (1 << 63) - 1, 1 << 63, u64::MAX] {
            d[m - 1] = high;
            let divisor = integer(&d);
            let a = integer(&words(m + k, &mut seed));
            assert_eq!(super::quotient(&a, &divisor), a.div_rem(&divisor));
            // Exact products and dividends on either side of a quotient carry.
            let power = BigUint::from(1u8) << (64 * k);
            let exact = &divisor * &power;
            let q = &power - 1u8;
            let r = &divisor - 1u8;
            assert_eq!(super::quotient(&(&exact - 1u8), &divisor), (q, r));
            assert_eq!(super::quotient(&exact, &divisor), (power, BigUint::ZERO));
        }
    }
}

#[test]
fn public_remainder_sign_and_rounded_quotient() {
    use crate::Status;
    let d = (BigUint::from(1u8) << 16384usize) + 17u8;
    let q = (BigUint::from(1u8) << 9000usize) - 1u8;
    let x = Decimal::from_parts(true, &d * &q + 42u8, -9).unwrap();
    let y = Decimal::from_parts(false, d.clone(), -9).unwrap();
    let mut ctx = Context::new(3200).unwrap();
    let (a, b) = ctx.div_rem(&x, &y);
    assert_eq!(a.coefficient(), q);
    assert_eq!(b.mantissa(), Some(42));
    assert_eq!((a.exponent(), b.exponent()), (0, -9));
    assert!(a.is_sign_negative() && b.is_sign_negative() && ctx.status().is_empty());
    let triple = Decimal::from_parts(false, &d * 3u8, -9).unwrap();
    let third = ctx.div(&y, &triple);
    assert_eq!(third.coefficient(), BigUint::from(10u8).pow(3200) / 3u8);
    assert_eq!(third.exponent(), -3200);
    assert_eq!(ctx.status(), Status::ROUNDED | Status::INEXACT);
}

/// Include the extra high reciprocal word for an exact power of the radix.
const INVERSE_TOP: u64 = {
    let mut d = [0; 25];
    d[24] = 1;
    let mut mu = [0; 27];
    super::inverse::invert(&d, &mut mu, &mut [0; 504]);
    mu[26]
};

#[test]
fn signed_newton_and_barrett_corrections() {
    use num_integer::Integer;

    use super::inverse::{barrett, invert};
    assert_eq!(INVERSE_TOP, 1);
    let mut seed = 0xb236796;
    for n in [
        2, 23, 24, 25, 26, 47, 48, 49, 50, 65, 97, 129, 193, 257, 514, 1025,
    ] {
        let radix = BigUint::from(1u8) << (64 * n);
        let mut d = words(n, &mut seed);
        let mut scratch = vec![u64::MAX; 20 * n + 4];
        let mut mu = vec![u64::MAX; n + 2];
        for style in 0..4 {
            match style {
                1 => d[n - 1] = 1,
                2 => {
                    d.fill(0);
                    d[n - 1] = 1;
                }
                3 => d.fill(u64::MAX),
                _ => {}
            }
            let divisor = integer(&d);
            invert(&d, &mut mu, &mut scratch);
            assert_eq!(integer(&mu), (&radix * &radix) / &divisor);
            for a in [
                &divisor * &radix - 1u8,
                &divisor * (&radix - 1u8),
                integer(&words(2 * n - 1, &mut seed)),
            ] {
                let mut input = a.to_u64_digits();
                input.resize(2 * n, 0);
                let mut out = vec![u64::MAX; n];
                barrett(&mut input, &d, &mut out, &mu, &mut scratch);
                assert_eq!((integer(&out), integer(&input)), a.div_rem(&divisor));
            }
        }
    }
}

#[test]
fn shared_inverse_handles_a_partial_leading_window() {
    use super::divide::use_inverse;
    assert!(!use_inverse(5 * 4096 - 1, 4096));
    assert_eq!(use_inverse(5 * 4096, 4096), cfg!(target_arch = "aarch64"));
    assert!(use_inverse(13 * 4096, 4096));
    assert!(use_inverse(5 * 8192, 8192));
    assert!(!use_inverse(13 * 4101, 4101));
    assert!(!use_inverse(5 * 6144, 6144));
    assert!(use_inverse(13 * 6144, 6144));
    let mut seed = 0xc0933;
    let d = integer(&words(8193, &mut seed));
    let q = integer(&words(4 * 8193 + 123, &mut seed));
    let rem = &d - 1u8;
    let a = Decimal::from_parts(false, &q * &d + &rem, 0).unwrap();
    let b = Decimal::from_parts(false, d, 0).unwrap();
    let mut ctx = Context::new(800000).unwrap();
    let (quotient, remainder) = ctx.div_rem(&a, &b);
    assert_eq!((quotient.coefficient(), remainder.coefficient()), (q, rem));
    assert!(ctx.status().is_empty());
}

#[test]
fn binary_square_windows() {
    let mut seed = 0x1247_0123;
    for n in [
        31, 128, 4095, 4096, 4097, 4100, 4101, 5120, 6144, 8192, 8193,
    ] {
        let x = integer(&words(n, &mut seed));
        assert_eq!(super::square(&x), &x * &x);
    }
    let sparse = BigUint::from(19u8) << (4095 * 64usize);
    assert_eq!(super::square(&sparse), &sparse * &sparse);
}
