//! Unsigned decimal coefficients and exact integer operations.

use alloc::borrow::Cow;
use core::cmp::Ordering;

use num_bigint::{BigInt, BigUint};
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

/// Digits converted directly before splitting repays the multiplications.
const LEAF: usize = 2048;

/// Convert numeric digits from the most significant. Joining halves with one
/// multiplication replaces the quadratic work of appending digits.
pub(crate) fn from_digits(digits: &[u8]) -> Option<BigUint> {
    if digits.len() <= LEAF {
        return BigUint::from_radix_be(digits, 10);
    }
    // Every split leaves LEAF * 2^k digits on the right, so all splits at
    // one level share a power.
    let mut powers = alloc::vec![ten(LEAF)];
    while LEAF << powers.len() < digits.len() {
        let next = powers.last().map(|p| p * p)?;
        powers.push(next);
    }
    join_digits(digits, &powers)
}

/// Convert at most LEAF * 2^k digits given k powers.
fn join_digits(digits: &[u8], powers: &[BigUint]) -> Option<BigUint> {
    let Some((power, rest)) = powers.split_last() else {
        return BigUint::from_radix_be(digits, 10);
    };
    match digits.len().checked_sub(LEAF << rest.len()) {
        Some(mid) if mid > 0 => {
            let (high, low) = digits.split_at_checked(mid)?;
            Some(join_digits(high, rest)? * power + join_digits(low, rest)?)
        }
        _ => join_digits(digits, rest),
    }
}

/// Bits in a radicand above which multiplication beats long division.
const ROOT_BITS: u64 = 1 << 14;

/// Approximate 2^k / sqrt(N) for the fraction N in [1/4,1) with the given
/// leading bits, by Newton's division-free iteration.
fn inverse_root(top: &BigUint, bits: usize, k: usize) -> BigUint {
    let one = BigUint::from(1u8);
    if k <= 64 {
        return ((one << (2 * k + bits)) / top).sqrt();
    }
    let half = k / 2 + 8;
    let r = inverse_root(top, bits, half);
    // Sixteen extra places of N keep its truncation out of the result.
    let places = bits.min(k + 16);
    let t = (&r * &r * (top >> (bits - places))) >> (2 * half + places - k);
    let three = BigUint::from(3u8) << k;
    if t >= three {
        return r << (k - half);
    }
    (r * (three - t)) >> (half + 1)
}

/// Integer square root and whether it is exact. The approximation needs no
/// proof because the remainder is checked and corrected at the end.
fn root(n: &BigUint) -> (BigUint, bool) {
    let long = |n: &BigUint| {
        let q = n.sqrt();
        let exact = &q * &q == *n;
        (q, exact)
    };
    if n.bits() < ROOT_BITS {
        return long(n);
    }
    // sqrt(n) = sqrt(N) 2^b. Find half its bits, then correct with the
    // remainder and the same reciprocal.
    let Ok(b) = usize::try_from(n.bits().div_ceil(2)) else {
        return long(n);
    };
    let h = b / 2 + 16;
    let top = n >> (2 * b - h - 16);
    let r = inverse_root(&top, h + 16, h);
    let mut q = BigInt::from((&top * &r) >> (h + 16)) << (b - h);
    let n = BigInt::from(n.clone());
    let rest = (&n - &q * &q) >> (b - 16);
    q += (rest * BigInt::from(r)) >> (h + 17);
    let mut rest = &n - &q * &q;
    for _ in 0..8 {
        if rest < BigInt::ZERO {
            q -= 1u8;
            rest += 2u8 * &q + 1u8;
        } else if rest > 2u8 * &q {
            rest -= 2u8 * &q + 1u8;
            q += 1u8;
        } else {
            return (q.into_parts().1, rest == BigInt::ZERO);
        }
    }
    long(&n.into_parts().1)
}

/// Divide out as many factors of the base as the limit allows. Double the
/// power after each success and halve it once one fails, so the work
/// follows the factors present rather than the limit.
pub(crate) fn divide_out(
    n: &mut BigUint,
    limit: u64,
    mut power: impl FnMut(u64) -> BigUint,
) -> u64 {
    let (mut count, mut step, mut growing) = (0, 1, true);
    if *n == BigUint::ZERO {
        return 0;
    }
    while step > 0 {
        if step <= limit - count {
            let (q, r) = n.div_rem(&power(step));
            if r == BigUint::ZERO {
                *n = q;
                count += step;
                if growing {
                    step *= 2;
                    continue;
                }
            }
        }
        growing = false;
        step /= 2;
    }
    count
}

/// Remove factors of five and return their number.
pub(crate) fn fives(n: &mut BigUint, limit: u64) -> u64 {
    divide_out(n, limit, |k| num_traits::Pow::pow(BigUint::from(5u8), k))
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

    /// Integer square root and whether it is exact.
    pub fn sqrt(&self) -> (Self, bool) {
        match self {
            Small(n) => {
                let q = n.isqrt();
                (Small(q), q * q == *n)
            }
            Large(n) => {
                let (q, exact) = root(n);
                (q.into(), exact)
            }
        }
    }

    /// Keep about the requested number of leading digits, at least that
    /// many when more were present, cutting a multiple of the given step.
    /// Return the places cut and whether they were nonzero.
    pub fn leading(&self, keep: usize, step: usize) -> Option<(Self, usize, bool)> {
        // Cutting a few digits would cost more than it saves.
        let Large(n) = self else { return None };
        let digits = ((u128::from(n.bits() - 1) * 84_732_411_018_727) >> 48) as usize + 1;
        if digits < keep.saturating_mul(2) {
            return None;
        }
        let cut = (digits - keep) / step * step;
        let (q, lost, _) = self.discard_known(cut as i64, false, digits as i64);
        Some((q, cut, lost))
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
                let max = strip_limit(n.trailing_zeros().unwrap_or(0), limit);
                let i = divide_out(n, max as u64, |k| ten(k as usize)) as usize;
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
    use alloc::{vec, vec::Vec};

    use super::{BigUint, Coeff, Small, fives, from_digits, root, strip_limit, ten};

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
    fn long_roots_match_long_division() {
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for bits in [8192usize, 8193, 9000, 16_384, 20_001, 65_537] {
            // Ones, a single bit and mixed bits, each around a square.
            let mut mixed = BigUint::from(1u8);
            while mixed.bits() < bits as u64 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                mixed = (mixed << 64usize) + x;
            }
            let one = BigUint::from(1u8);
            for q in [&one << bits, (&one << bits) - 1u8, mixed] {
                let square = &q * &q;
                assert_eq!(root(&square), (q.clone(), true));
                assert_eq!(root(&(&square - 1u8)), (&q - 1u8, false));
                assert_eq!(root(&(&square + 1u8)), (q.clone(), false));
                // The last integer below the next square, and an odd length.
                assert_eq!(root(&(&square + (&q << 1usize))), (q.clone(), false));
                let odd = (&square << 1usize) + 1u8;
                assert_eq!(root(&odd).0, odd.sqrt());
            }
        }
    }

    #[test]
    fn split_digits_match_direct_conversion() {
        let digits: Vec<u8> = (0..40_000u32).map(|i| (i * i / 7 % 10) as u8).collect();
        for n in [1, 2, 2047, 2048, 2049, 4095, 4096, 4097, 6144, 8193, 40_000] {
            for s in [digits.get(..n).unwrap(), &vec![9; n], &vec![0; n]] {
                assert_eq!(from_digits(s), BigUint::from_radix_be(s, 10), "{n}");
            }
        }
        assert_eq!(from_digits(&[]), BigUint::from_radix_be(&[], 10));
        assert_eq!(from_digits(&[1, 10]), None);
    }

    #[test]
    fn factors_stop_at_the_limit() {
        for count in [0u32, 1, 2, 3, 4, 7, 100, 129] {
            for limit in [0u64, 1, 2, 5, 64, 100, u64::MAX] {
                let mut n = BigUint::from(5u8).pow(count) * 7u8;
                let taken = fives(&mut n, limit);
                assert_eq!(taken, limit.min(count.into()));
                assert_eq!(n, BigUint::from(5u8).pow(count - taken as u32) * 7u8);
            }
        }
        let mut zero = BigUint::ZERO;
        assert_eq!(fives(&mut zero, u64::MAX), 0);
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
