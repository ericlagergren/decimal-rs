//! Regression tests against an independently computed binary integer.
use alloc::vec;

use num_integer::Integer;

use super::{BASE, BigUint, Coeff, Small, ten};
use crate::{Context, Decimal, Status};

#[test]
fn carry_demotion_and_padding() {
    let edge = BigUint::from(u128::MAX);
    let x = Coeff::from(&edge + 1u8);
    assert!(matches!(x,Coeff::Large(ref w) if w.len()==3));
    assert_eq!(x.sub(&Small(1)), Small(u128::MAX));
    assert_eq!(Small(u128::MAX).add(&Small(1)), x);
    let mut n = Small(1);
    for i in 1..=100 {
        n = n.scale(19);
        assert_eq!(n.digits(), 19 * i + 1);
        assert_eq!(n.trailing(), 19 * i);
        let z = n.sub(&Small(1));
        assert_eq!(z.add(&Small(1)), n);
        assert_eq!(z.decimal_string(), "9".repeat(19 * i));
        assert_eq!(z.big(), ten(19 * i) - 1u8);
    }
    let mut n = Coeff::pack(vec![0, 0, 1, 0, 0]);
    assert_eq!(n, Small(10u128.pow(38)));
    assert_eq!(n.strip(19), 19);
    assert_eq!(n, Small(BASE as u128));
}

#[test]
fn direct_radix_arithmetic() {
    let mut seed = 0x6bc121960u64;
    let mut operand = |n: usize| {
        let mut a = BigUint::ZERO;
        for _ in 0..n {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            a = a * BASE + seed % BASE;
        }
        a
    };
    for (n, m) in [
        (3, 1),
        (4, 2),
        (5, 3),
        (33, 32),
        (65, 33),
        (129, 64),
        (192, 96),
        (397, 160),
        (513, 257),
        (1024, 512),
        (1088, 1024),
    ] {
        let a = operand(n);
        for b in [operand(m), ten(19 * (m - 1)), ten(19 * m) - 1u8] {
            let x = Coeff::from(a.clone());
            let y = Coeff::from(b.clone());
            assert_eq!(x.big(), a);
            assert_eq!(y.big(), b);
            assert_eq!(x.add(&y).big(), &a + &b);
            assert_eq!(x.sub(&y).big(), &a - &b);
            assert_eq!(x.mul(&y).big(), &a * &b);
            let (q, r) = x.div_rem(&y);
            assert_eq!((q.big(), r.big()), a.div_rem(&b));
            let exact = x.mul(&y);
            assert_eq!(exact.div_rem(&y), (x.clone(), Small(0)));
        }
    }
}

#[test]
fn decimal_guard_sticky_and_zero_groups() {
    let high = ten(51) + 7u8;
    for n in [1, 18, 19, 20, 37, 38, 39, 57, 58, 96] {
        let power = ten(n);
        let half = &power / 2u8;
        for r in [&half - 1u8, half.clone(), &half + 1u8] {
            let x = Coeff::from(&high * &power + &r);
            let (q, lost, side) = x.discard(n as i64, false);
            assert_eq!((q.big(), lost, side), (high.clone(), true, r.cmp(&half)));
        }
    }
    let text = "100000000000000000000000000000000000000000000000000000001.5000";
    let x: Decimal = text.parse().unwrap();
    assert_eq!(x.to_string(), text);
    assert_eq!(x.trailing_zeros(), 3);
    assert_eq!(x.digit_at(-1), Some(5));
    let mut c = Context::new(x.precision() - 4).unwrap();
    let r = c.round(&x);
    assert_eq!(r.coefficient(), ten(56) + 2u8);
    assert_eq!(c.status(), Status::ROUNDED | Status::INEXACT);
}

/// Inspection of the inline case remains available during const evaluation.
const INSPECT: (usize, i64, Option<u8>, bool) = {
    static VALUE: Decimal = Decimal::new(1200, 2);
    let x = &VALUE;
    (x.precision(), x.adjusted(), x.digit_at(0), x.is_even())
};
#[test]
fn const_inspection() {
    assert_eq!(INSPECT, (4, 1, Some(2), true));
}

#[test]
fn transform_padding_and_toom_signs() {
    let mut seed = 0x13760190u64;
    for n in [
        159usize, 160, 319, 320, 383, 384, 447, 448, 512, 513, 516, 517, 576, 704, 1025, 2049,
    ] {
        let h = n.div_ceil(3);
        let mut a = vec![0; h];
        a.resize(2 * h, BASE - 1);
        a.resize(n - 1, 0);
        a.push(1);
        let a = Coeff::pack(a);
        let mut b = vec![0; n];
        for word in &mut b {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            *word = seed % BASE;
        }
        let b = Coeff::pack(b);
        let c = Coeff::pack(vec![BASE - 1; n]);
        for (x, y) in [(&a, &c), (&b, &a), (&c, &c)] {
            assert_eq!(x.mul(y).big(), x.big() * y.big());
        }
    }
}

#[test]
fn barrett_partial_then_full_windows() {
    for (m, top, windows) in [(2048, 1, 4), (2049, BASE - 1, 4), (2077, 1, 8)] {
        let mut d = vec![BASE - 1; m - 1];
        d.push(top);
        let d = Coeff::pack(d);
        let q = Coeff::pack(vec![BASE - 2; windows * m + 127]);
        let r = d.sub(&Small(1));
        // Build the dividend independently, including the final correction.
        let a = Coeff::from(q.big() * d.big() + r.big());
        assert_eq!(a.div_rem(&d), (q, r));
    }
}

#[test]
fn columns_and_paired_subtract() {
    for n in [13usize, 14, 15, 16, 23, 24, 31, 47, 48, 49, 95, 96] {
        let x = ten(19 * n) - 1u8;
        let y = ten(19 * (n + 3)) - 3u8;
        let a = Coeff::from(x.clone());
        let b = Coeff::from(y.clone());
        assert_eq!(a.mul(&b).big(), &x * &y);
        for d in [1, 2, BASE - 1] {
            let u = Coeff::from(&x * d + (&x - 1u8));
            assert_eq!(u.div_rem(&a), (Small(d as u128), a.sub(&Small(1))));
        }
    }
}

#[test]
fn machine_and_decimal_carry_boundaries() {
    for n in [3, 4, 17, 48, 129, 2048] {
        let high = ten(19 * n);
        let ones = Coeff::from(&high - 1u8);
        let limit = Coeff::from(high.clone());
        assert_eq!(ones.add(&Small(1)), limit);
        assert_eq!(limit.sub(&Small(1)), ones);
        assert_eq!(ones.add(&ones).big(), &high * 2u8 - 2u8);
        for digit in [0, 1, u64::MAX - BASE, BASE - 2, BASE - 1] {
            let x = Coeff::pack(vec![digit; n]);
            assert_eq!(x.add(&ones).sub(&ones), x);
        }
    }
}

#[test]
fn prefix_requires_strict_enclosure() {
    let b = Coeff::from(ten(19 * 96 - 1) + 13u8);
    let exact = b.mul(&Small(17));
    assert_eq!(exact.inexact_prefix(&b, 0, 2), None);
    assert_eq!(exact.sub(&Small(1)).inexact_prefix(&b, 0, 2), None);
    let a = exact.add(&b.div_rem(&Small(3)).0);
    for shift in [-1, 0, 1, 19, 37] {
        let (q, r) = if shift >= 0 {
            a.scaled_div(&b, shift as usize)
        } else {
            a.div_rem(&b.scale(1))
        };
        assert_ne!(r, Small(0));
        assert_eq!(a.inexact_prefix(&b, shift, 42), Some(q));
    }
    let num = Decimal::from(a.big());
    let den = Decimal::from(b.big());
    let mut cx = Context::new(4).unwrap();
    assert_eq!(cx.div_int(&num, &den), Decimal::from(17));
    assert_eq!(cx.div(&num, &den).to_string(), "17.33");
    assert_eq!(cx.status(), Status::ROUNDED | Status::INEXACT);
    for k in [15, 16, 17, 39, 40, 41, 63, 64] {
        let x = ten(19 * (96 + k)) - 17u8;
        let (q, r) = Coeff::from(x.clone()).div_rem(&b);
        assert_eq!((q.big(), r.big()), x.div_rem(&b.big()));
    }
}

#[test]
fn native_square_neighbors() {
    for n in [2usize, 3, 4, 5, 6, 7, 8, 9, 15, 17, 48, 97, 512] {
        for x in [ten(19 * n) - 1u8, ten(19 * n), ten(19 * n) + 37u8] {
            let square = &x * &x;
            for y in [
                &square - 1u8,
                square.clone(),
                &square + 1u8,
                &square + (&x << 1usize),
            ] {
                let (s, r) = Coeff::from(y.clone()).sqrt_rem();
                assert_eq!(s.big(), y.sqrt());
                assert_eq!(s.mul(&s).add(&r).big(), y);
                assert!(r <= s.add(&s));
            }
        }
    }
}

#[test]
fn native_factor_ladder() {
    for p in [2u8, 5] {
        for n in [0u32, 1, 18, 19, 20, 56, 57, 58, 133, 134, 1025, 4096] {
            let power = BigUint::from(p).pow(n);
            for cap in [0, 1, 18, 19, 20, 55, 76, 512, 8192] {
                let mut x = Coeff::from(&power * 7u8);
                let k = x.remove_prime(p, cap);
                assert_eq!(k, cap.min(n as usize));
                assert_eq!(x.big() * BigUint::from(p).pow(k as u32), &power * 7u8);
            }
            let d = Coeff::from(&power * 3u8);
            assert_eq!(
                Small(1).exact_ratio(&d),
                Err(crate::ExactDivisionError::NonTerminating)
            );
            let (val, k) = Small(3).exact_ratio(&d).unwrap();
            assert_eq!(k, n as usize);
            assert_eq!(val.big(), BigUint::from(10 / p).pow(n));
        }
    }
    let x = Coeff::from(ten(256) * 25u8);
    let d = Coeff::from(ten(300) * 32u8);
    let (q, k) = x.exact_ratio(&d).unwrap();
    assert_eq!(k, 49);
    assert_eq!(q.big() * d.big(), x.big() * ten(k));
}

#[test]
fn public_limb_roundtrip() {
    use crate::{ConversionError, DecimalUint};
    static INLINE: Decimal = Decimal::new(10000000000000000000, 0);
    const WORDS: crate::CoefficientLimbs<'static> = INLINE.coefficient_limbs();
    assert_eq!(WORDS.as_slice(), &[0, 1]);
    assert_eq!(DecimalUint::new(0).limbs().as_slice(), &[0]);
    assert_eq!(
        Decimal::from_decimal_limbs(false, &[BASE], 0),
        Err(ConversionError::Invalid)
    );
    assert_eq!(
        Decimal::from_decimal_limbs(false, &[], i64::MIN),
        Err(ConversionError::Range)
    );
    let zero = Decimal::from_decimal_limbs(true, &[], 5).unwrap();
    assert!(zero.is_sign_negative() && zero.is_zero());
    for n in [3usize, 31, 32, 33, 63, 64, 65, 128, 129, 512, 2049] {
        let words = vec![BASE - 1; n];
        let original = words.as_ptr();
        let x = DecimalUint::from_limbs_le(words).unwrap();
        let d = Decimal::from_coefficient(true, x, -7).unwrap();
        assert_eq!(d.coefficient_limbs().as_slice().as_ptr(), original);
        let x = d.into_coefficient();
        let binary = BigUint::from(x.clone());
        assert_eq!(binary, ten(19 * n) - 1u8);
        assert_eq!(DecimalUint::from(binary), x);
        assert_eq!(x.mul(&x).sqrt_rem(), (x.clone(), DecimalUint::new(0)));
        assert_eq!(x.div_rem(&DecimalUint::new(0)), None);
        assert!(DecimalUint::new(1).checked_sub(&x).is_none());
        let output = x.into_limbs_le();
        assert_eq!(output.as_ptr(), original);
    }
    for n in [31usize, 32, 33, 63, 64, 65, 256, 1024] {
        let high = BigUint::from(1u8) << (64 * n);
        for value in [high.clone(), &high - 1u8, high + 1u8] {
            assert_eq!(BigUint::from(DecimalUint::from(value.clone())), value);
        }
    }
}

#[test]
fn native_decimal_windows_and_residues() {
    let x = ten(19 * 47) + ten(113) + 123u8;
    let a = Coeff::from(x.clone());
    for n in [
        0,
        1,
        18,
        19,
        20,
        38,
        39,
        113,
        114,
        19 * 47,
        19 * 47 + 1,
        1000,
    ] {
        assert_eq!(a.low(n).big(), &x % ten(n));
        assert_eq!(a.scale(n).big(), &x * ten(n));
    }
    for d in [
        BigUint::from(1u8),
        BigUint::from(35u8),
        ten(41) + 13u8,
        ten(901) - 7u8,
    ] {
        let y = Coeff::from(d.clone());
        let m = &d * 2u8;
        for shift in [0u64, 1, 19, 512, 65537, 1_000_000_000_000_000_000] {
            let scaled = &x * BigUint::from(10u8).modpow(&shift.into(), &m);
            assert_eq!(a.shifted_residue(&y, shift).big(), scaled % &m);
        }
    }
    for n in [0, 1, 2, 3, 7, 10] {
        assert_eq!(a.pow(n).big(), x.pow(n as u32));
    }
}

#[test]
fn rejected_and_canceled_small_primes() {
    for p in [3u8, 7, 11, 13, 17, 19, 23, 29, 31] {
        for prime in [2u8, 5] {
            let power = Coeff::pow_word(prime, 512);
            let d = power.mul(&Small(p as u128));
            assert_eq!(
                Small(1).exact_ratio(&d),
                Err(crate::ExactDivisionError::NonTerminating)
            );
            assert_eq!(
                Small(p as u128).exact_ratio(&d),
                Small(1).exact_ratio(&power)
            );
            assert_eq!(
                Small(p as u128).exact_ratio(&d.mul(&Small(p as u128))),
                Err(crate::ExactDivisionError::NonTerminating)
            );
        }
    }
}

#[test]
fn stack_root_boundaries() {
    for x in [
        BigUint::from(u128::MAX) + 1u8,
        ten(57) - 1u8,
        ten(57),
        ten(76) - 1u8,
    ] {
        let s = x.sqrt();
        let (q, r) = Coeff::from(x.clone()).sqrt_rem();
        assert_eq!(q.big(), s);
        assert_eq!(r.big(), x - &s * &s);
    }
    for d in [39usize, 40, 44, 56, 57, 58, 60, 73, 74, 75, 76] {
        for leading in [1u8, 3, 4, 7, 9] {
            let x = ten(d - 1) * leading + ten(d / 2) - 1u8;
            let (q, r) = Coeff::from(x.clone()).sqrt_rem();
            assert_eq!(q.big(), x.sqrt());
            assert_eq!(r.big(), x - q.big().pow(2));
        }
    }
}

#[test]
fn medium_product_transitions() {
    for n in [39, 40, 41, 447, 448, 511, 512, 576, 577, 640, 641, 832, 833] {
        let x = Coeff::pack(vec![BASE - 1; n]);
        let mut y = vec![BASE - 1; n];
        y.split_at_mut(n / 3).1.fill(0);
        y.split_at_mut(n - 2).1.fill(1);
        let y = Coeff::pack(y);
        assert_eq!(x.mul(&y).big(), x.big() * y.big(), "width {n}");
    }
}

#[test]
fn shifted_divisors_preserve_low_remainder() {
    for n in [1, 2, 19, 65, 256] {
        let unit = ten(19 * n);
        for d in [
            BigUint::from(1u8),
            BigUint::from(BASE - 1),
            ten(19 * 40) + 7u8,
        ] {
            let y = d * &unit;
            let want_q = ten(19 * 66) - 1u8;
            let divisor = Coeff::from(y.clone());
            for r in [BigUint::ZERO, &unit - 1u8, &y - 1u8] {
                let x = Coeff::from(&y * &want_q + &r);
                let (q, rem) = x.div_rem(&divisor);
                assert_eq!(q.big(), want_q);
                assert_eq!(rem.big(), r);
            }
        }
    }
}

#[test]
fn dense_and_saturated_recursive_windows() {
    for k in [
        15, 16, 23, 24, 31, 32, 33, 47, 48, 49, 63, 64, 95, 96, 127, 128,
    ] {
        for m in [k, 2 * k + 1, 3 * k + 1, 4 * k + 1] {
            let v = ten(19 * m) - 7u8;
            let q = ten(19 * k) - 1u8;
            let x = &v * &q + (&v - 1u8);
            let d = Coeff::from(v.clone());
            let (quotient, remainder) = Coeff::from(x).div_rem(&d);
            assert_eq!(quotient.big(), q);
            assert_eq!(remainder.big(), &v - 1u8);
            let x = ten(19 * (m + k) - 1) + ten(19 * m + 1) + 5u8;
            let (q, r) = Coeff::from(x.clone()).div_rem(&d);
            assert_eq!((q.big(), r.big()), x.div_rem(&v));
        }
    }
}

#[test]
fn known_squares() {
    for x in [0, 1, u64::MAX as u128, 1u128 << 64, u128::MAX] {
        let y = Small(x).square();
        assert_eq!(matches!(y, Small(_)), x.checked_mul(x).is_some());
        assert_eq!(y.big(), BigUint::from(x).pow(2));
    }
    for n in [3, 13, 14, 15, 39, 40, 47, 48, 63, 64, 65, 129] {
        let x = ten(19 * n) - 3u8;
        let a = Coeff::from(x.clone());
        let square = &x * &x;
        assert_eq!(a.pow(2).big(), square);
        assert_eq!(a.pow(5).big(), x.pow(5));
        let y = Coeff::from(square.clone());
        assert_eq!(y.sqrt_rem(), (a.clone(), Small(0)));
        assert_eq!(y.sub(&Small(1)).sqrt().0.big(), &x - 1u8);
        let shift = 131071u64;
        let m = &x * 2u8;
        assert_eq!(
            Small(7).shifted_residue(&a, shift).big(),
            BigUint::from(10u8).modpow(&shift.into(), &m) * 7u8 % &m
        );
    }
}

#[test]
fn shifted_residue_reuses_scratch() {
    // Start with a wide coefficient. Both a sparse and a dense exponent
    // reach repeated full-width products, including transform squares.
    for n in [1, 2, 3, 24, 48, 128, 385, 961] {
        let d = ten(19 * n) - 37u8;
        let modulus = &d * 2u8;
        let x = &d - 137u8;
        let a = Coeff::from(x.clone());
        let b = Coeff::from(d);
        for shift in [2_097_153u64, 2_097_151] {
            let power = BigUint::from(10u8).modpow(&shift.into(), &modulus);
            assert_eq!(a.shifted_residue(&b, shift).big(), &x * power % &modulus);
        }
    }
}

#[test]
fn reduce_owned_products() {
    let mut scratch = super::Scratch::default();
    for n in [129, 1, 65, 3, 16, 2] {
        // The remaining divisor can be just one word after the shift.
        for skip in [0, 7, 51] {
            let m = (ten(19 * n) - 1u8) * ten(19 * skip);
            let d = Coeff::from(m.clone());
            for r in [BigUint::ZERO, &m - 1u8, BigUint::from(1u8)] {
                for q in [BigUint::ZERO, BigUint::from(1u8), ten(19 * n) - 1u8] {
                    let a = Coeff::from(&m * q + &r);
                    assert_eq!(scratch.reduce(a, &d), Coeff::from(r.clone()));
                }
            }
        }
    }
}

/// Compare the word shifts used for alignment and rounding against
/// independently scaled binary integers, including exact word cuts.
#[test]
fn decimal_shifts_across_words() {
    let x = Coeff::pack(vec![BASE - 1, 0, 1, BASE / 2, BASE - 1, 1]);
    let n = x.big();
    for places in 1..=x.digits() {
        let power = ten(places);
        assert_eq!(x.scale(places).big(), &n * &power);
        let (q, lost, side) = x.discard(places as i64, false);
        let (want, rem) = n.div_rem(&power);
        assert_eq!(q.big(), want);
        assert_eq!(lost, rem != BigUint::ZERO);
        assert_eq!(side, (rem * 2u8).cmp(&power));
    }
}
