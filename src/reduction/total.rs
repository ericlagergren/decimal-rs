//! Exact sums of nearby decimals in one pass over the inputs.
//!
//! A sum is one signed integer at the finest exponent so far. That needs no
//! digits, unlike the windows in [`super::bins`], but the exponents have to
//! stay close enough together for a small buffer. None or false stands for a
//! sum that does not, which the caller then replays in windows.

use super::bins::trim;
pub(super) use crate::limbs::Total;
use crate::{
    bounded::{Value, Wide},
    limbs::quotient,
};

impl<const L: usize> Total<L> {
    /// No terms.
    pub(super) const ZERO: Self = Self::new();

    /// Add an exact term. Return false if the buffer is too short.
    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) const fn add(&mut self, x: &Value) -> bool {
        self.add_limbs(x.m.as_limbs(), x.e, x.neg)
    }
}

/// Quotient of nonzero integers times 10^e, with a sticky tail. Without a
/// tail the exponent is as close to the preferred one as possible.
pub(super) const fn ratio(n: &[u64], d: &[u64], e: i64, neg: bool, preferred: i64) -> Value {
    let (m, k, tail) = quotient(n, d);
    let v = Value {
        m: Wide::from_limbs(m),
        e: e - k,
        neg,
        tail,
    };
    trim(v, preferred)
}

#[cfg(all(test, feature = "alloc"))]
mod tests {
    use std::vec::Vec;

    use super::{Total, Value, Wide, ratio};
    use crate::{BigUint, limbs::bits};

    /// Read little-endian limbs.
    fn big(a: &[u64]) -> BigUint {
        BigUint::from_bytes_le(&a.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>())
    }

    fn ten(n: u64) -> BigUint {
        BigUint::from(10u8).pow(n as u32)
    }

    /// Random limbs up to a random length, with runs of zeros and ones.
    fn limbs<const N: usize>(state: &mut u64) -> [u64; N] {
        let mut next = || {
            *state ^= *state << 13;
            *state ^= *state >> 7;
            *state ^= *state << 17;
            *state
        };
        let n = next() as usize % N + 1;
        let mut a = [0; N];
        for limb in a.iter_mut().take(n) {
            *limb = match next() % 6 {
                0 => 0,
                1 => u64::MAX,
                2 => next() >> (next() % 64),
                _ => next(),
            };
        }
        a
    }

    #[expect(clippy::indexing_slicing, reason = "a sign is at most one")]
    fn check_sums<const L: usize>() {
        let mut state = L as u64;
        let (mut full, mut short) = (0, 0);
        for _ in 0..4000 {
            let mut total = Total::<L>::ZERO;
            // Both sums at the finest exponent that can occur.
            let mut want = [BigUint::ZERO, BigUint::ZERO];
            const LEAST: i64 = -300;
            loop {
                let m = limbs::<8>(&mut state);
                let e =
                    (state >> 8) as i64 % (8 * L as i64) - (state >> 20) as i64 % (14 * L as i64);
                let x = Value::new(state >> 40 & 1 == 0, Wide::from_limbs(m), e);
                if !total.add(&x) {
                    // The term or the whole range of exponents must be long.
                    let low = total.exponent().min(e);
                    let span = (total.exponent().max(e) - low) as u64;
                    assert!(
                        u64::from(bits(&m)).max(total.top) + 10 * span / 3 + 130 > 64 * L as u64
                    );
                    short += 1;
                    break;
                }
                want[usize::from(x.neg)] += big(&m) * ten((e - LEAST) as u64);
                let (z, neg) = total.finish();
                let z = big(&z) * ten((total.exponent().min(200) - LEAST) as u64);
                let [a, b] = &want;
                assert_eq!(
                    (z, neg),
                    if a >= b {
                        (a - b, false)
                    } else {
                        (b - a, true)
                    }
                );
                full += 1;
                if state >> 50 & 7 == 0 {
                    break;
                }
            }
        }
        assert!(full > 1000 && short > 100, "{full} {short}");
    }

    #[test]
    fn sums_match_big_integers() {
        check_sums::<8>();
        check_sums::<16>();
    }

    #[test]
    fn ratios_match_big_integers() {
        let mut state = 3;
        for i in 0..40_000 {
            let mut n = limbs::<16>(&mut state);
            let mut d = limbs::<16>(&mut state);
            if i % 3 == 0 {
                // An exact quotient by a short divisor.
                let q = limbs::<3>(&mut state);
                let m = limbs::<3>(&mut state);
                n = [0; 16];
                let z = (big(&q) * big(&m)).to_u64_digits();
                n.iter_mut().zip(z).for_each(|(a, b)| *a = b);
                d = [0; 16];
                d.iter_mut().zip(m).for_each(|(a, b)| *a = b);
            }
            if bits(&n) == 0 || bits(&d) == 0 {
                continue;
            }
            let preferred = i64::from(i % 90) - 60;
            let v = ratio(&n, &d, 5, i % 2 == 0, preferred);
            let shift = 5 - v.e;
            let (mut a, mut b) = (big(&n), big(&d));
            if shift >= 0 {
                a *= ten(shift as u64);
            } else {
                b *= ten(-shift as u64);
            }
            let (q, rem) = (&a / &b, &a % &b);
            assert_eq!(big(v.m.as_limbs()), q);
            assert_eq!((v.tail, v.neg), (rem != BigUint::ZERO, i % 2 == 0));
            if v.tail {
                assert!(q >= ten(79));
            } else if v.e < preferred {
                assert_ne!(&q % 10u8, BigUint::ZERO, "every zero is removed");
            }
        }
    }
}
