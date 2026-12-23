//! Unsigned decimal coefficients and exact integer operations.

use alloc::borrow::Cow;
use core::cmp::Ordering;

use num_bigint::BigUint;
use num_integer::Integer;
use num_traits::ToPrimitive;

use self::Coeff::{Large, Small};
use crate::bounded::compact::{POW10, compact_digits};

/// Keep the common case entirely on the stack. Large always exceeds u128::MAX.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Coeff {
    /// An inline coefficient, including zero.
    Small(u128),
    /// An allocated coefficient strictly greater than `u128::MAX`.
    Large(BigUint),
}

/// Compute an exact power of ten for a bounded digit count.
pub(crate) fn ten(n: usize) -> BigUint {
    if let Some(&v) = POW10.get(n) {
        return v.into();
    }

    // Avoid repeated general-purpose exponentiation by squaring for 2^n.
    num_traits::Pow::pow(BigUint::from(5u8), n) << n
}

/// Each removable decimal zero needs a factor of two. A bit count
/// can exceed usize even when the limb array fits in memory.
fn strip_limit(twos: u64, limit: usize) -> usize {
    usize::try_from(twos).unwrap_or(usize::MAX).min(limit)
}

impl From<BigUint> for Coeff {
    fn from(n: BigUint) -> Self {
        match n.to_u128() {
            Some(v) => Small(v),
            None => Large(n),
        }
    }
}

impl Ord for Coeff {
    fn cmp(&self, b: &Self) -> Ordering {
        match (self, b) {
            (Small(x), Small(y)) => x.cmp(y),
            (Large(x), Large(y)) => x.cmp(y),
            (Small(_), _) => Ordering::Less,
            _ => Ordering::Greater,
        }
    }
}

impl PartialOrd for Coeff {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}

impl Coeff {
    /// Copy the magnitude into an arbitrary-precision integer.
    pub fn big(&self) -> BigUint {
        match self {
            Small(v) => (*v).into(),
            Large(v) => v.clone(),
        }
    }

    /// Borrow large magnitudes for read-only integer operations. Compact
    /// coefficients need an owned integer only on the BigUint fallback.
    pub fn as_big(&self) -> Cow<'_, BigUint> {
        match self {
            Small(n) => Cow::Owned((*n).into()),
            Large(n) => Cow::Borrowed(n),
        }
    }

    /// Return the decimal length, counting zero as one digit.
    #[inline]
    pub fn digits(&self) -> usize {
        match self {
            Small(v) => compact_digits(*v),
            Large(v) => {
                // floor(log10(2) * 2^48). The estimate for the top bit is at most one digit low.
                let d = (((v.bits() - 1) as u128 * 84732411018727) >> 48) as usize + 1;
                d + usize::from(v >= &ten(d))
            }
        }
    }

    /// Test parity without allocating a copy of the coefficient.
    pub fn odd(&self) -> bool {
        match self {
            Small(n) => n & 1 == 1,
            Large(n) => n.bit(0),
        }
    }

    /// Return the units digit used for parity and 05UP rounding.
    pub fn last(&self) -> u8 {
        match self {
            Small(n) => (n % 10) as u8,
            Large(n) => (n % 10u8).to_u8().unwrap_or(0),
        }
    }

    /// Multiply by ten to the given power, promoting on overflow.
    pub fn scale(&self, n: usize) -> Self {
        if n == 0 || *self == Small(0) {
            return self.clone();
        }
        if let Small(x) = self
            && let Some(z) = POW10.get(n).and_then(|k| x.checked_mul(*k))
        {
            return Small(z);
        }
        (self.big() * ten(n)).into()
    }

    /// Add magnitudes without rounding.
    pub fn add(&self, b: &Self) -> Self {
        if let (Small(x), Small(y)) = (self, b)
            && let Some(z) = x.checked_add(*y)
        {
            return Small(z);
        }
        match (self, b) {
            (Large(n), Small(m)) | (Small(m), Large(n)) => Large(n + *m),
            (Large(n), Large(m)) => Large(n + m),
            _ => (self.big() + b.big()).into(),
        }
    }

    /// Subtract a magnitude no greater than the receiver.
    pub fn sub(&self, b: &Self) -> Self {
        if let (Small(x), Small(y)) = (self, b) {
            return Small(x - y);
        }
        (self.big() - b.as_big().as_ref()).into()
    }

    /// Multiply exactly, preserving the compact representation of zero.
    pub fn mul(&self, b: &Self) -> Self {
        if let (Small(x), Small(y)) = (self, b)
            && let Some(z) = x.checked_mul(*y)
        {
            return Small(z);
        }
        match (self, b) {
            (Large(n), Small(m)) | (Small(m), Large(n)) => {
                if *m == 0 {
                    Small(0)
                } else if let Ok(m) = u64::try_from(*m) {
                    Large(n * m)
                } else {
                    Large(n * *m)
                }
            }
            (Large(n), Large(m)) => Large(n * m),
            _ => (self.big() * b.big()).into(),
        }
    }

    /// Try an exact quotient without allocating the requested precision.
    /// After common factors cancel, a finite decimal denominator has only
    /// twos and fives. The binary case can use a shift instead of a gcd.
    pub fn terminating(&self, d: u128) -> Option<(Self, u32)> {
        if d == 0 {
            return None;
        }
        let k = d.trailing_zeros();
        if !d.is_power_of_two() {
            let Small(n) = self else { return None };
            if (*n).is_multiple_of(d) {
                return Some((Small(n / d), 0));
            }
            if !d.is_multiple_of(5) {
                return None;
            }
            let common = u128::gcd(n, &d);
            let (numerator, denominator) = (*n / common, d / common);
            let twos = denominator.trailing_zeros();
            let mut odd = denominator >> twos;
            let mut fives = 0;
            while odd.is_multiple_of(5) {
                odd /= 5;
                fives += 1;
            }
            if odd != 1 {
                return None;
            }
            let places = twos.max(fives);
            let factor = 5u128
                .checked_pow(places - fives)?
                .checked_mul(1u128 << (places - twos))?;
            return Some((Small(numerator.checked_mul(factor)?), places));
        }
        match self {
            Small(n) => {
                let common = n.trailing_zeros().min(k);
                let shift = k - common;
                let m = (n >> common).checked_mul(5u128.checked_pow(shift)?)?;
                Some((Small(m), shift))
            }
            Large(n) => {
                let common = n.trailing_zeros().unwrap_or(0).min(u64::from(k)) as u32;
                let shift = k - common;
                let mut m = n >> common;
                if shift > 0 {
                    m *= BigUint::from(5u8).pow(shift);
                }
                Some((m.into(), shift))
            }
        }
    }

    /// Generate the quotient in chunks when multiplying by 10^n would
    /// overflow u128. Each remainder is strictly smaller than the divisor.
    pub fn scaled_div(&self, b: &Self, n: usize) -> (Self, Self) {
        if let (Small(a), Small(d)) = (self, b) {
            if let Some(v) = POW10.get(n).and_then(|k| a.checked_mul(*k)) {
                return (Small(v / d), Small(v % d));
            }
            if n <= 76 && *d < POW10[37] {
                let block = 38 - b.digits();
                let (mut q, mut r) = (*a / d, *a % d);
                let mut left = n;
                while left > 0 {
                    let step = left.min(block);
                    let Some(&k) = POW10.get(step) else { break };
                    let Some(v) = r.checked_mul(k) else { break };
                    let Some(next) = q.checked_mul(k).and_then(|x| x.checked_add(v / d)) else {
                        break;
                    };
                    q = next;
                    r = v % d;
                    left -= step;
                }
                if left == 0 {
                    return (Small(q), Small(r));
                }
            }
        }
        if n == 0 {
            return self.div_rem(b);
        }
        self.scale(n).div_rem(b)
    }

    /// Divide by a positive magnitude, returning quotient and remainder.
    pub fn div_rem(&self, b: &Self) -> (Self, Self) {
        if let (Small(x), Small(y)) = (self, b) {
            return (Small(x / y), Small(x % y));
        }
        let (q, r) = self.as_big().div_rem(&b.as_big());
        (q.into(), r.into())
    }

    /// Remove decimal places, retaining just enough information to round once.
    pub fn discard(&self, n: i64, sticky: bool) -> (Self, bool, Ordering) {
        self.discard_known(n, sticky, self.digits() as i64)
    }

    /// As `discard`, with a known digit count. The cut must be nonnegative.
    pub fn discard_known(&self, n: i64, sticky: bool, digits: i64) -> (Self, bool, Ordering) {
        if n == 0 {
            return (self.clone(), sticky, Ordering::Less);
        }
        if n > digits {
            return (Small(0), sticky || *self != Small(0), Ordering::Less);
        }
        let (q, nonzero, half) = match (self, POW10.get(n as usize)) {
            (Small(x), Some(&d)) => {
                let r = x % d;
                (Small(x / d), r != 0, r.cmp(&(d / 2)))
            }
            _ => {
                let d = ten(n as usize);
                let (q, r) = self.as_big().div_rem(&d);
                (q.into(), r != BigUint::ZERO, (r << 1usize).cmp(&d))
            }
        };
        (q, nonzero || sticky, half.then(sticky.cmp(&false)))
    }

    /// Remove at most the requested number of trailing zeros and return the
    /// count.
    pub fn strip(&mut self, limit: usize) -> usize {
        if *self == Small(0) {
            return 0;
        }
        match self {
            Small(n) => {
                let mut i = 0;
                while i < limit && *n % 10 == 0 {
                    *n /= 10;
                    i += 1;
                }
                i
            }
            Large(n) => {
                let mut i = 0;
                // Test blocks from largest to smallest for long runs of trailing zeros.
                let max = strip_limit(n.trailing_zeros().unwrap_or(0), limit);
                if max != 0 {
                    for bit in (0..=max.ilog2()).rev() {
                        let k = 1usize << bit;
                        if k + i > max {
                            continue;
                        }
                        let (q, r) = n.div_rem(&ten(k));
                        if r == BigUint::ZERO {
                            *n = q;
                            i += k;
                        }
                    }
                }
                if let Some(v) = n.to_u128() {
                    *self = Small(v)
                }
                i
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{BigUint, Coeff, Small, strip_limit, ten};

    #[test]
    fn binary_zero_count_can_exceed_a_word() {
        // Simulate the count without constructing a 512 MiB coefficient.
        for twos in [1u64 << 32, (1u64 << 32) + 1, u64::MAX] {
            assert_eq!(strip_limit(twos, 73), 73);
            assert_eq!(strip_limit(twos, 0), 0);
        }
        assert_eq!(strip_limit(17, 73), 17);
    }

    #[test]
    fn strip_across_multiple_limbs() {
        let mut n = Coeff::from(BigUint::from(10u8).pow(150) * 8u8);
        assert_eq!(n.strip(73), 73);
        assert_eq!(n, Coeff::from(ten(77) * 8u8));
        assert_eq!(n.strip(100), 77);
        assert_eq!(n, Small(8));
    }
}
