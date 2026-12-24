//! Symmetric multiplication for promoted rational components.
use alloc::vec;

use super::magnitude::Coeff;
use crate::BigUint;

/// A square has one diagonal and two identical triangles. Use this
/// bounded quadratic kernel only for medium inputs. Very large squares
/// still benefit from the general multiplier's recursive algorithms.
pub(super) fn square(a: &Coeff) -> Coeff {
    if let Coeff::Large(n) = a
        && (1536..=4096).contains(&n.bits())
    {
        // Subtractive Karatsuba skips an entire subproduct for equal
        // halves. Preserve that path for repeated blocks and all ones.
        let len = n.iter_u64_digits().len();
        if len > 32
            && len.is_multiple_of(2)
            && n.iter_u64_digits()
                .take(len / 2)
                .eq(n.iter_u64_digits().skip(len / 2))
        {
            return a.mul(a);
        }
        return Coeff::Large(triangle(n));
    }
    a.mul(a)
}

/// Accumulate one copy of each product x[i] * x[j] with i < j.
/// The final carry of row i lands at n + i, beyond all previous rows.
/// Add the diagonal while doubling the triangle, two digits at a time.
#[expect(
    clippy::indexing_slicing,
    reason = "i < n, row ends at n + i < 2n, chunks have two words"
)]
fn triangle(a: &BigUint) -> BigUint {
    let x = a.to_u64_digits();
    let n = x.len();
    let mut out = vec![0u64; 2 * n];
    for (i, &y) in x.iter().enumerate() {
        let mut carry = 0u64;
        let row = &mut out[2 * i + 1..];
        for (v, &u) in row.iter_mut().zip(&x[i + 1..]) {
            let t = u as u128 * y as u128 + *v as u128 + carry as u128;
            *v = t as u64;
            carry = (t >> 64) as u64;
        }
        row[n - i - 1] = carry;
    }
    let mut carry = 0u128;
    for (pair, &v) in out.as_chunks_mut::<2>().0.iter_mut().zip(&x) {
        let diagonal = v as u128 * v as u128;
        let lo = pair[0] as u128 * 2 + (diagonal as u64) as u128 + carry;
        let hi = pair[1] as u128 * 2 + (diagonal >> 64) + (lo >> 64);
        pair[0] = lo as u64;
        pair[1] = hi as u64;
        carry = hi >> 64;
    }
    debug_assert_eq!(carry, 0);
    super::lehmer::pack(&out)
}

#[cfg(test)]
mod tests {
    use super::{BigUint, triangle};

    #[test]
    fn triangle_carries_and_gaps() {
        let mut seed = 917203u64;
        for len in 0..=98 {
            let n = BigUint::new(
                (0..2 * len)
                    .map(|_| {
                        seed ^= seed << 13;
                        seed ^= seed >> 7;
                        seed ^= seed << 17;
                        seed as u32
                    })
                    .collect(),
            );
            let p = BigUint::from(1u8) << (64usize * len);
            for x in [n, &p - 1u8, &p + 1u8, &p + (&p >> 93usize) + 3u8] {
                assert_eq!(triangle(&x), &x * &x);
            }
        }
    }
}
