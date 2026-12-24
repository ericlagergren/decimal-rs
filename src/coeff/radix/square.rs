//! Known squares in base 10^19. The caller owns the output and scratch.
use super::{column_split, mul, product, school, space};

/// Tiny rows avoid the cost of normalizing each diagonal.
const ROW: usize = 14;
/// Keep the general subquadratic algorithms above the leaf range.
const LEAF: usize = 64;

/// Scratch in words, excluding the double-width output.
pub(super) const fn workspace(n: usize) -> usize {
    if n <= LEAF { 0 } else { space(n) }
}

/// Fill all 2n words, including a possible high zero.
pub(super) const fn write(z: &mut [u64], a: &[u64], s: &mut [u64]) {
    if a.len() > LEAF {
        product(z, a, a, s);
    } else if a.len() < ROW {
        school(z, a, a);
    } else {
        triangle(z, a);
    }
}

/// Each column has one pair (i,j) and its mirror for i < j, plus
/// an unpaired term for even k. Double the entire extended accumulator
/// before adding that term and the carry, never a single u128 product.
const fn triangle(z: &mut [u64], a: &[u64]) {
    let n = a.len();
    let mut carry = 0u128;
    let mut k = 0;
    while k < 2 * n - 1 {
        let start = (k + 1).saturating_sub(n);
        let count = k.div_ceil(2) - start;
        let left = a.split_at(start).1.split_at(count).0;
        let right = a.split_at(k / 2 + 1).1.split_at(count).0;
        let mut low = 0u128;
        let mut wraps = 0u64;
        let mut i = 0;
        while i < count {
            let (v, c) = low.overflowing_add(mul(left[i], right[count - 1 - i]));
            wraps += c as u64;
            low = v;
            i += 1;
        }
        wraps = (wraps << 1) | (low >> 127) as u64;
        let center = if k & 1 == 0 {
            mul(a[k / 2], a[k / 2])
        } else {
            0
        };
        // carry <= n*(B-1), so center+carry fits even for maximum digits.
        let (v, c) = (low << 1).overflowing_add(center + carry);
        (carry, z[k]) = column_split(wraps + c as u64, v);
        k += 1;
    }
    debug_assert!(carry < super::B);
    z[k] = carry as u64;
}

#[test]
fn triangle_columns() {
    use alloc::vec;

    use num_bigint::BigUint;

    use super::BASE;

    const MAX: u64 = BASE - 1;
    const SAMPLE: [u64; 6] = {
        let mut out = [0; 6];
        triangle(&mut out, &[MAX; 3]);
        out
    };
    assert_eq!(SAMPLE, [1, 0, 0, MAX - 1, MAX, MAX]);
    let value = |x: &[u64]| x.iter().rev().fold(BigUint::ZERO, |a, &b| a * BASE + b);
    for n in 1..=LEAF + 1 {
        let mut a = vec![MAX; n];
        let mut out = vec![u64::MAX; 2 * n];
        for pattern in 0..3 {
            if pattern == 1 {
                for v in a.iter_mut().step_by(2) {
                    *v = 0;
                }
            }
            if pattern == 2 {
                a.fill(0);
                a[n - 1] = 1;
            }
            let x = value(&a);
            let want = &x * &x;
            triangle(&mut out, &a);
            assert_eq!(value(&out), want);
            out.fill(u64::MAX);
            write(&mut out, &a, &mut vec![u64::MAX; workspace(n)]);
            assert!(out.iter().all(|&d| d < BASE));
            assert_eq!(value(&out), want);
        }
    }
}
