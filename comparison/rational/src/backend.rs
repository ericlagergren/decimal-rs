//! Include both conversions when evaluating a different integer backend.
use decimal::BigUint;
use malachite_base::num::arithmetic::traits::Gcd;
use malachite_nz::natural::Natural;

/// Convert a borrowed BigUint directly to native 64-bit limbs.
fn to_natural(x: &BigUint) -> Natural {
    Natural::from_owned_limbs_asc(x.to_u64_digits())
}

/// Restore the portable base-2^32 representation expected by BigUint.
fn from_natural(x: Natural) -> BigUint {
    BigUint::new(
        x.into_limbs_asc()
            .into_iter()
            .flat_map(|x| [x as u32, (x >> 32) as u32])
            .collect(),
    )
}

/// Input cloning and output conversion are inside the timed region.
pub fn gcd(a: &BigUint, b: &BigUint) -> BigUint {
    from_natural(to_natural(a).gcd(to_natural(b)))
}

#[cfg(test)]
mod tests {
    use num_integer::Integer;

    use super::{BigUint, from_natural, gcd, to_natural};

    #[test]
    fn round_trip_with_internal_zeros() {
        for k in [0usize, 1, 31, 32, 33, 63, 64, 65, 127, 128, 129, 1024, 4096] {
            let p = BigUint::from(1u8) << k;
            for x in [
                BigUint::ZERO,
                &p - 1u8,
                p.clone(),
                &p + 1u8,
                (&p << 129usize) + &p,
            ] {
                assert_eq!(from_natural(to_natural(&x)), x);
                assert_eq!(gcd(&x, &p), x.gcd(&p));
            }
        }
    }
}
