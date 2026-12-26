//! Check the native U512 representation against base-2^64 limbs.
use crate::bounded::{POWERS, Wide, digits};

/// Compare independently, from the most significant unequal limb.
fn at_least(a: [u64; 8], b: [u64; 8]) -> bool {
    for i in (0..8).rev() {
        if a[i] != b[i] {
            return a[i] > b[i];
        }
    }
    true
}

/// Check the defining decimal interval for every coefficient, including zero.
#[kani::proof]
#[kani::unwind(10)]
fn digit_interval() {
    let a: [u64; 8] = kani::any();
    let m = Wide::from_limbs(a);
    let n = digits(m) as usize;
    assert!((1..=155).contains(&n));
    assert!(n == 1 || at_least(a, POWERS[n - 1].into_limbs()));
    assert!(n == 155 || !at_least(a, POWERS[n].into_limbs()));
}

/// Validate the entire table in the reverse direction. Dividing each entry
/// by ten must recover its predecessor exactly, including all eight limbs.
const _: () = {
    let mut i = 0;
    while i < POWERS.len() {
        let a = POWERS[i].into_limbs();
        let mut carry = 0u128;
        let mut j = 8;
        while j != 0 {
            j -= 1;
            if i == 0 {
                assert!(a[j] == (j == 0) as u64);
            } else {
                let pair = (carry << 64) | a[j] as u128;
                assert!(pair / 10 == POWERS[i - 1].into_limbs()[j] as u128);
                carry = pair % 10;
            }
        }
        assert!(carry == 0);
        i += 1;
    }
};

/// Link the zero predicate, compact dispatch and both output conversions
/// to the same little-endian interpretation used by the division proof.
#[kani::proof]
#[kani::unwind(65)]
fn representation() {
    let a: [u64; 8] = kani::any();
    let tail = kani::any();
    let m = Wide::from_limbs(a);
    let v = crate::bounded::Value {
        neg: kani::any(),
        m,
        e: kani::any(),
        tail,
    };
    let [lo, hi, c, d, e, f, g, h] = a;
    let fits = c | d | e | f | g | h == 0;
    let word = ((hi as u128) << 64) | lo as u128;
    assert!(m.into_limbs() == a);
    assert!(m.is_zero() == (fits && word == 0));
    assert!(v.exact_zero() == (fits && word == 0 && !tail));
    assert!((m.bit_len() <= 128) == fits);
    assert!(m.wrapping_to::<u128>() == word);
    assert!(u128::try_from(m).ok() == fits.then_some(word));
    assert!(Wide::from(word).into_limbs() == [lo, hi, 0, 0, 0, 0, 0, 0]);
}
