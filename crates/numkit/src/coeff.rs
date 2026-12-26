//! Unsigned magnitudes shared by finite decimals and NaN diagnostics.
//!
//! Small holds every value through u128::MAX. Large stores base-10¹⁹ words
//! least significant first and requires a nonzero high word. Repack after
//! shrinking so equality and size checks can rely on the variant. The bridge
//! handles binary integers at the edges of the decimal word algorithms.

use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use core::{cmp::Ordering, fmt::Write};

use num_bigint::BigUint;
use num_integer::Integer;
use num_traits::ToPrimitive;

mod bridge;
pub(crate) use bridge::{import, leaf};
mod ntt;
mod radix;
pub(crate) use radix::Workspace;
pub(crate) mod uint;
pub(crate) mod wide;
mod words;
use self::{
    Coeff::{Large, Small},
    radix::{BASE, Scratch},
};
use crate::bounded::compact::{POW10, compact_digits};

/// Keep the common case entirely on the stack. Large always exceeds u128::MAX.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum Coeff {
    /// An inline coefficient, including zero.
    Small(u128),
    /// Canonical little-endian base-10^19 limbs with nonzero top word.
    /// The magnitude always exceeds u128::MAX.
    Large(Vec<u64>),
}

/// Square-free screen for nonterminating denominators.
const WHEEL: u64 = 3 * 7 * 11 * 13 * 17 * 19 * 23 * 29;

/// Compute an exact power of ten for a bounded digit count.
pub(crate) fn ten(n: usize) -> BigUint {
    if let Some(&v) = POW10.get(n) {
        return v.into();
    }

    if let Some(v) = crate::decimal::quad::ten(n) {
        return v;
    }

    // Avoid repeated general-purpose exponentiation by squaring for 2^n.
    num_traits::Pow::pow(BigUint::from(5u8), n) << n
}

/// Group numeric digits from the right. A full group fits one u64.
pub(crate) fn from_digits(digits: &[u8]) -> Option<Coeff> {
    let mut words = Vec::with_capacity(digits.len().div_ceil(19));
    for chunk in digits.rchunks(19) {
        let mut x = 0;
        for &d in chunk {
            if d > 9 {
                return None;
            }
            x = x * 10 + u64::from(d);
        }
        words.push(x);
    }
    Some(Coeff::pack(words))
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

/// Integer square root and whether it is exact, by Zimmermann's recursion.
/// The root of the leading half determines the next half by one division.
pub(crate) fn root(n: &BigUint) -> (BigUint, bool) {
    /// Root and remainder for a leading digit of at least a quarter of
    /// the radix, i.e. a bit length equal to `bits` or one less.
    fn parts(n: BigUint, bits: u64) -> (BigUint, BigUint) {
        if bits <= 128 {
            let m = n.to_u128().unwrap_or_default();
            let r = m.isqrt();
            return (r.into(), (m - r * r).into());
        }
        // Digits of l bits, with 4 l <= bits and an even leading part.
        let l = bits / 4;
        let mask = (BigUint::from(1u8) << l) - 1u8;
        let low = &n & &mask;
        let mid = (&n >> l) & &mask;
        let (s, r) = parts(n >> (2 * l), bits - 2 * l);
        let (q, u) = ((r << l) + mid).div_rem(&(&s << 1usize));
        let mut root = (s << l) + &q;
        let mut rest = (u << l) + low;
        let square = wide::square(&q);
        if rest < square {
            // One correction suffices for a normalized argument.
            rest += (&root << 1usize) - 1u8;
            root -= 1u8;
        }
        (root, rest - square)
    }
    let bits = n.bits();
    if bits == 0 {
        return (BigUint::ZERO, true);
    }
    // An even shift to an even length halves exactly in the root.
    let shift = bits & 1;
    let wide = bits + shift;
    // Pad so that every level splits into whole digits.
    let mut size = wide;
    let mut pad = 0;
    if size > 128 {
        let target = size.next_multiple_of(8);
        pad = target - size;
        size = target;
    }
    // An exact root of the padded square ends in half the padding.
    let (root, rest) = parts(n << pad, size);
    (root >> (pad / 2), rest == BigUint::ZERO)
}

impl From<BigUint> for Coeff {
    fn from(n: BigUint) -> Self {
        match n.to_u128() {
            Some(v) => Small(v),
            None => import(&n),
        }
    }
}

impl Ord for Coeff {
    fn cmp(&self, b: &Self) -> Ordering {
        match (self, b) {
            (Small(x), Small(y)) => x.cmp(y),
            (Large(x), Large(y)) => x
                .len()
                .cmp(&y.len())
                .then_with(|| x.iter().rev().cmp(y.iter().rev())),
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
    /// Canonicalize at every arithmetic boundary, including a three-word
    /// coefficient that fits in 128 bits after cancellation.
    fn pack(mut words: Vec<u64>) -> Self {
        let mut result = Self::pack_reusing(&mut words);
        if let Large(words) = &mut result
            && words.capacity() / 4 > words.len()
        {
            words.shrink_to_fit();
        }
        result
    }

    /// Keep spare capacity for the next operation when the value fits inline.
    fn pack_reusing(words: &mut Vec<u64>) -> Self {
        while words.last() == Some(&0) {
            words.pop();
        }
        if words.len() <= 3
            && let Some(x) = words.iter().rev().try_fold(0u128, |x, &y| {
                x.checked_mul(BASE as u128)?.checked_add(y as u128)
            })
        {
            return Small(x);
        }
        Large(core::mem::take(words))
    }

    /// Borrow promoted limbs or unpack an inline magnitude into a local buffer.
    const fn words<'a>(&'a self, buf: &'a mut [u64; 3]) -> &'a [u64] {
        match self {
            Large(w) => w.as_slice(),
            Small(x) => {
                let mut v = *x;
                let mut count = 0;
                while let [slot, ..] = buf.split_at_mut(count).1 {
                    *slot = (v % BASE as u128) as u64;
                    count += 1;
                    v /= BASE as u128;
                    if v == 0 {
                        break;
                    }
                }
                buf.split_at(count).0
            }
        }
    }

    /// Read the digits of a significand that can contain a point, given
    /// their number. Every other byte must be a digit.
    pub fn from_text(s: &[u8], count: usize) -> Option<Self> {
        let mut words = Vec::with_capacity(count.div_ceil(19));
        // Only the leading word can be short.
        let mut room = (count + 18) % 19 + 1;
        let mut word = 0u64;
        for mut part in s.split(|&b| b == b'.') {
            while !part.is_empty() {
                let (head, rest) = part.split_at(part.len().min(room).min(16));
                let n = crate::literal::parse::sixteen(crate::literal::parse::load(head))?;
                word = word * 10u64.pow(head.len() as u32) + n;
                room -= head.len();
                if room == 0 {
                    words.push(word);
                    (word, room) = (0, 19);
                }
                part = rest;
            }
        }
        words.reverse();
        Some(Self::pack(words))
    }

    /// Export only for consumers of a binary integer.
    pub fn big(&self) -> BigUint {
        match self {
            Small(n) => (*n).into(),
            Large(w) => bridge::export(w),
        }
    }

    /// Render exactly 19 digits for every word below the top one.
    pub fn decimal_string(&self) -> String {
        let w = match self {
            Small(n) => return n.to_string(),
            Large(w) => w,
        };
        let mut s = String::with_capacity(self.digits());
        if let Some((top, rest)) = w.split_last() {
            let _ = write!(s, "{top}");
            for x in rest.iter().rev() {
                let mut digits = [0; 19];
                crate::literal::format::put(&mut digits, *x);
                s.push_str(core::str::from_utf8(&digits).unwrap_or_default());
            }
        }
        s
    }

    /// Numeric base-ten digits for inspection and logical operations.
    pub fn decimal_digits(&self) -> Vec<u8> {
        let mut digits = self.decimal_string().into_bytes();
        for d in &mut digits {
            *d -= b'0';
        }
        digits
    }

    /// Return the decimal length, counting zero as one digit.
    #[cfg_attr(not(debug_assertions), inline(always))]
    pub const fn digits(&self) -> usize {
        match self {
            Small(v) => compact_digits(*v),
            Large(w) => {
                19 * (w.len() - 1)
                    + compact_digits(match w.as_slice() {
                        [.., n] => *n as u128,
                        [] => 0,
                    })
            }
        }
    }

    /// Test parity without allocating a copy of the coefficient.
    pub const fn odd(&self) -> bool {
        match self {
            Small(n) => *n & 1 == 1,
            Large(n) => matches!(n.as_slice(), [w, ..] if *w & 1 == 1),
        }
    }

    /// Return the units digit used for parity and 05UP rounding.
    pub const fn last(&self) -> u8 {
        match self {
            Small(n) => (*n % 10) as u8,
            Large(n) => match n.as_slice() {
                [w, ..] => (*w % 10) as u8,
                [] => 0,
            },
        }
    }

    /// Digit at a zero-based offset from the units digit.
    pub const fn digit(&self, i: usize) -> u8 {
        let mut buf = [0; 3];
        let a = self.words(&mut buf);
        if i / 19 >= a.len() {
            return 0;
        }
        let [digit, ..] = a.split_at(i / 19).1 else {
            return 0;
        };
        (*digit / 10u64.pow((i % 19) as u32) % 10) as u8
    }

    /// Count removable zeros without copying the coefficient.
    pub const fn trailing(&self) -> usize {
        if matches!(self, Small(0)) {
            return 0;
        }
        radix::trailing(self.words(&mut [0; 3]), usize::MAX)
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
        if matches!(self, Small(_))
            && let Some(z) = self.scale_limbs(n)
        {
            return z;
        }
        radix::scale(self.words(&mut [0; 3]), n)
    }

    /// Split the sum at the receiver's units digit. The receiver fills
    /// the precision and b has at most that many digits before shifting
    /// right by 1..=19 places. The fraction is in units of 10^(-places).
    #[inline]
    pub(crate) fn shifted_sum(
        &self,
        b: &Self,
        places: usize,
        sub: bool,
        out: &mut Vec<u64>,
    ) -> Option<(Self, u64)> {
        match (self, b) {
            (Large(a), _) => {
                let mut buf = [0; 3];
                let words = b.words(&mut buf);
                Some(if sub {
                    radix::shifted_sum::<true>(a, words, places, out)
                } else {
                    radix::shifted_sum::<false>(a, words, places, out)
                })
            }
            (Small(a), Small(b)) => {
                let d = *POW10.get(places)?;
                let (q, r) = (b / d, b % d);
                let (sum, fraction) = if !sub {
                    (a.checked_add(q)?, r)
                } else if r == 0 {
                    (a - q, 0)
                } else {
                    (a - q - 1, d - r)
                };
                Some((Small(sum), fraction as u64))
            }
            _ => None,
        }
    }

    /// Add one unit to the magnitude, promoting on overflow.
    pub(crate) fn increment(&mut self) {
        match self {
            Large(words) => radix::increment(words),
            Small(n) if *n < u128::MAX => *n += 1,
            Small(_) => *self = self.add(&Small(1)),
        }
    }

    /// Add magnitudes without rounding.
    #[inline]
    pub fn add(&self, b: &Self) -> Self {
        if let (Small(x), Small(y)) = (self, b)
            && let Some(z) = x.checked_add(*y)
        {
            return Small(z);
        }
        self.add_words(b)
    }

    /// Add beyond one native integer, outside the caller's short path.
    #[inline(never)]
    fn add_words(&self, b: &Self) -> Self {
        radix::sum::<false>(self.words(&mut [0; 3]), b.words(&mut [0; 3]))
    }

    /// Subtract a magnitude no greater than the receiver.
    pub fn sub(&self, b: &Self) -> Self {
        if let (Small(x), Small(y)) = (self, b) {
            return Small(x - y);
        }
        radix::sum::<true>(self.words(&mut [0; 3]), b.words(&mut [0; 3]))
    }

    /// Multiply exactly, preserving the compact representation of zero.
    pub fn mul(&self, b: &Self) -> Self {
        self.mul_with(b, &mut Scratch::default())
    }

    /// Borrow scratch for the promoted product only.
    fn mul_with(&self, b: &Self, scratch: &mut Scratch) -> Self {
        if let (Small(x), Small(y)) = (self, b)
            && let Some(z) = x.checked_mul(*y)
        {
            return Small(z);
        }
        if *self == Small(0) || *b == Small(0) {
            return Small(0);
        }
        radix::multiply(self.words(&mut [0; 3]), b.words(&mut [0; 3]), scratch)
    }

    /// Exact square when the operation already establishes equal factors.
    pub(crate) fn square(&self) -> Self {
        self.square_with(&mut Scratch::default())
    }

    /// Borrow scratch for the promoted square only.
    fn square_with(&self, scratch: &mut Scratch) -> Self {
        if let Small(x) = self
            && let Some(z) = x.checked_mul(*x)
        {
            return Small(z);
        }
        radix::square(self.words(&mut [0; 3]), scratch)
    }

    /// Exponentiation by squaring using the same product dispatch as Decimal.
    fn pow_word(p: u8, n: usize) -> Self {
        Small(p as u128).pow(n)
    }

    /// Exact integer power, including x^0 = 1.
    pub(crate) fn pow(&self, mut n: usize) -> Self {
        if n == 2 {
            return self.square();
        }
        let mut result = Small(1);
        let mut power = self.clone();
        while n > 0 {
            if n & 1 == 1 {
                result = if result == Small(1) {
                    power.clone()
                } else {
                    result.mul(&power)
                };
            }
            n >>= 1;
            if n > 0 {
                power = power.square();
            }
        }
        result
    }

    /// Keep the low decimal places without constructing the divisor.
    pub(crate) fn low(&self, places: usize) -> Self {
        if places == 0 {
            return Small(0);
        }
        if places >= self.digits() {
            return self.clone();
        }
        if let Small(x) = self {
            return Small(x % 10u128.pow(places as u32));
        }
        let mut buf = [0; 3];
        let (whole, tail) = self.words(&mut buf).split_at(places / 19);
        let mut digits = whole.to_vec();
        if !places.is_multiple_of(19)
            && let Some(&next) = tail.first()
        {
            digits.push(next % 10u64.pow((places % 19) as u32));
        }
        Self::pack(digits)
    }

    /// Compute self * 10^shift mod 2d, retaining quotient parity for ties.
    /// No aligned value or explicit power at the scale of shift is built.
    pub(crate) fn shifted_residue(&self, d: &Self, mut shift: u64) -> Self {
        let modulus = d.add(d);
        let mut result = self.div_rem(&modulus).1;
        let mut scratch = Scratch::default();
        let mut factor = Small(10);
        while shift > 0 && result != Small(0) {
            if shift & 1 != 0 {
                let product = result.mul_with(&factor, &mut scratch);
                result = scratch.reduce(product, &modulus);
            }
            shift >>= 1;
            if shift != 0 {
                let square = factor.square_with(&mut scratch);
                factor = scratch.reduce(square, &modulus);
            }
        }
        result
    }

    /// Remove up to limit factors of p (2 or 5) from a positive integer.
    /// The low word determines the first 19 factors. For larger valuations
    /// multiply by (10/p)^step and count decimal zeros. Capping that count at
    /// step gives exactly min(step,v_p(n)), even when both primes divide n.
    fn remove_prime(&mut self, p: u8, limit: usize) -> usize {
        if limit == 0 || !self.last().is_multiple_of(p) || *self == Small(0) {
            return 0;
        }
        let mut word = self.words(&mut [0; 3]).first().copied().unwrap_or_default();
        let mut count = 0;
        let mut divisor = 1u128;
        while count < limit && count < 19 && word.is_multiple_of(p as u64) {
            word /= p as u64;
            divisor *= p as u128;
            count += 1;
        }
        *self = self.div_rem(&Small(divisor)).0;
        if count < 19 {
            return count;
        }
        let other = 10 / p;
        let mut step = 38;
        let mut factor = Self::pow_word(other, step);
        while count < limit && self.last().is_multiple_of(p) {
            if step > limit - count {
                step = limit - count;
                factor = Self::pow_word(other, step);
            }
            let scaled = self.mul(&factor);
            let take = scaled.trailing().min(step);
            if take < step {
                *self = self
                    .mul(&Self::pow_word(other, take))
                    .discard(take as i64, false)
                    .0;
                return count + take;
            }
            *self = scaled.discard(step as i64, false).0;
            count += step;
            if count < limit && self.last().is_multiple_of(p) && step <= (limit - count) / 2 {
                factor = factor.square();
                step *= 2;
            }
        }
        count
    }

    /// Residue modulo the product of all primes below 30 except 2 and 5.
    /// The modulus is below 2^30, so the Horner step fits a u64.
    const fn small_residue(&self) -> u64 {
        let mut buf = [0; 3];
        let words = self.words(&mut buf);
        let mut i = words.len();
        let mut r = 0;
        while i != 0 {
            i -= 1;
            let Some(&w) = words.split_at(i).1.first() else {
                break;
            };
            r = (r * (BASE % WHEEL) + w % WHEEL) % WHEEL;
        }
        r
    }

    /// Return the exact quotient coefficient and required decimal places.
    /// Check the coprime part before applying the precision limit.
    pub(crate) fn exact_ratio(
        &self,
        den: &Self,
    ) -> Result<(Self, usize), crate::ExactDivisionError> {
        // A terminating ratio has den | self*10^k. Every common factor
        // of den and WHEEL must therefore divide self. Passing this cheap
        // screen is only necessary. The exact test still follows.
        if self < den && (den.last().is_multiple_of(2) || den.last().is_multiple_of(5)) {
            let g = den.small_residue().gcd(&WHEEL);
            if g != 1 && !self.small_residue().is_multiple_of(g) {
                return Err(crate::ExactDivisionError::NonTerminating);
            }
        }
        let mut d = den.clone();
        let common = d.strip(usize::MAX);
        let mut twos = common + d.remove_prime(2, usize::MAX);
        let mut fives = common + d.remove_prime(5, usize::MAX);
        let mut a = if d == Small(1) {
            self.clone()
        } else {
            let (q, r) = self.div_rem(&d);
            if r != Small(0) {
                return Err(crate::ExactDivisionError::NonTerminating);
            }
            q
        };
        let canceled = a.strip(twos.min(fives));
        twos -= canceled;
        fives -= canceled;
        twos -= a.remove_prime(2, twos);
        fives -= a.remove_prime(5, fives);
        let k = twos.max(fives);
        if k > crate::MAX_PRECISION {
            return Err(crate::ExactDivisionError::Limit);
        }
        if twos < k {
            a = a.mul(&Self::pow_word(2, k - twos));
        }
        if fives < k {
            a = a.mul(&Self::pow_word(5, k - fives));
        }
        Ok((a, k))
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
            let (numerator, denominator, _) = crate::cancel::cancel(*n, d);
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
            Large(_) => {
                // 10^k / 2^k is integral. Strip only the extra places.
                let (mut q, r) = self.scale(k as usize).div_rem(&Small(d));
                debug_assert_eq!(r, Small(0));
                let removed = q.strip(k as usize);
                Some((q, k - removed as u32))
            }
        }
    }

    /// Certify an inexact floor quotient after applying a signed decimal shift.
    /// Truncating the magnitudes to leading words gives x in [a,a+1)
    /// and y in [b,b+1), in their respective units. For positive x,y,
    /// a/(b+1) < x/y < (a+1)/b. A common integer part proves the
    /// quotient and a nonzero remainder, without reading either low tail.
    pub(crate) fn inexact_prefix(&self, divisor: &Self, shift: i64, digits: usize) -> Option<Self> {
        let (Large(x), Large(y)) = (self, divisor) else {
            return None;
        };
        let keep = digits.div_ceil(19) + 3;
        if x.len().min(y.len()) / 2 < keep {
            return None;
        }
        let a = Self::pack(x.split_at(x.len() - keep).1.to_vec());
        let b = Self::pack(y.split_at(y.len() - keep).1.to_vec());
        let adjusted = shift + 19 * (x.len() as i64 - y.len() as i64);
        let floor = |v: Self, d: Self| {
            if adjusted >= 0 {
                v.scaled_div(&d, adjusted as usize).0
            } else {
                v.div_rem(&d.scale((-adjusted) as usize)).0
            }
        };
        let lower = floor(a.clone(), b.add(&Small(1)));
        let upper = floor(a.add(&Small(1)), b);
        (lower == upper).then_some(lower)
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
        let (s, r) = self.sqrt_rem();
        (s, r == Small(0))
    }

    /// Root and remainder entirely in decimal words. For T=B^k, split
    /// n=(s²+r)T²+mT+l. Choosing k=floor((len−1)/4) guarantees s>=T.
    /// If rT+m=2sq+t then q<=T and n=(sT+q)²+tT+l−q².
    /// A negative residual needs exactly one decrement since q²<=T².
    fn sqrt_rem(&self) -> (Self, Self) {
        let words = match self {
            Small(n) => {
                let s = n.isqrt();
                return (Small(s), Small(n - s * s));
            }
            Large(w) => w,
        };
        let k = (words.len() - 1) / 4;
        if k == 0 {
            let (s, r) = radix::root_leaf(words);
            return (Small(s), Small(r));
        }
        let (lo, rest) = words.split_at(k);
        let (mid, hi) = rest.split_at(k);
        let (s, r) = Self::pack(hi.to_vec()).sqrt_rem();
        let (q, t) = r.append(mid).div_rem(&s.add(&s));
        let root = s.scale(19 * k).add(&q);
        let pos = t.append(lo);
        let neg = q.square();
        if pos < neg {
            let adjusted = root.sub(&Small(1));
            let delta = root.add(&adjusted);
            (adjusted, delta.sub(&neg.sub(&pos)))
        } else {
            (root, pos.sub(&neg))
        }
    }

    /// Concatenate an exact-width low part, including its high zero words.
    fn append(&self, lo: &[u64]) -> Self {
        let mut w = lo.to_vec();
        w.extend_from_slice(self.words(&mut [0; 3]));
        Self::pack(w)
    }

    /// Keep about the requested number of leading digits, at least that
    /// many when more were present, cutting a multiple of the given step.
    /// Return the places cut and whether they were nonzero.
    pub fn leading(&self, keep: usize, step: usize) -> Option<(Self, usize, bool)> {
        // Cutting a few digits would cost more than it saves.
        let Large(_) = self else { return None };
        let digits = self.digits();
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
        radix::quotient(self.words(&mut [0; 3]), b.words(&mut [0; 3]))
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
            (Small(_), None) if n <= 39 => self
                .cut_limbs(n as usize, digits as usize)
                .unwrap_or_else(|| radix::discard(self.words(&mut [0; 3]), n as usize)),
            _ => radix::discard(self.words(&mut [0; 3]), n as usize),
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
                let most = i64::try_from(limit).unwrap_or(i64::MAX);
                let (q, i) =
                    crate::limbs::strip_by_inverse::<2>([*n as u64, (*n >> 64) as u64], most);
                *n = u128::from(q[1]) << 64 | u128::from(q[0]);
                i as usize
            }
            Large(n) => {
                let count = radix::trailing(n, limit);
                if count != 0 {
                    *self = radix::discard(n, count).0;
                }
                count
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use alloc::{vec, vec::Vec};
    use core::cmp::Ordering;

    use super::{BigUint, Coeff, Small, fives, from_digits, root, ten};

    /// Decimal length on either side of a power and after binary conversion.
    #[test]
    fn power_comparison() {
        for n in (39..400).chain([1023, 1024, 4095, 10_007, 65_535]) {
            let t = ten(n);
            for (v, want) in [
                (&t - 1u8, Ordering::Less),
                (t.clone(), Ordering::Equal),
                (&t + 1u8, Ordering::Greater),
                (&t - (&t >> 90), Ordering::Less),
                (&t + (&t >> 90), Ordering::Greater),
                (&t * 9u8, Ordering::Greater),
                (&t / 9u8, Ordering::Less),
            ] {
                let digits = n + usize::from(want != Ordering::Less);
                assert_eq!(Coeff::from(v).digits(), digits);
            }
        }
    }

    /// The defining inequality, near squares and at every length.
    #[test]
    fn integer_roots() {
        let mut n = BigUint::from(3u8);
        for i in 0..700u32 {
            n = (&n * &n + i) % (BigUint::from(1u8) << (i + 1)) + (BigUint::from(1u8) << i);
            for v in [n.clone(), &n * &n, &n * &n - 1u8, &n * &n + 1u8] {
                let (r, exact) = root(&v);
                assert_eq!(&r * &r == v, exact);
                assert!(&r * &r <= v, "{v}");
                assert!((&r + 1u8) * (&r + 1u8) > v, "{v}");
            }
        }
        for bits in [4095, 4096, 4097, 20_000] {
            let ones: BigUint = (BigUint::from(1u8) << bits) - 1u8;
            assert_eq!(root(&(&ones * &ones)), (ones.clone(), true));
            assert_eq!(root(&(&ones * &ones - 1u8)), (&ones - 1u8, false));
            assert_eq!(root(&ones).0, ones.sqrt());
        }
    }

    #[test]
    fn maximal_strip_limit() {
        let mut x = Coeff::from(ten(175));
        assert_eq!(x.strip(usize::MAX), 175);
        assert_eq!(x, Small(1));
    }

    /// Quotient, inexactness and midpoint against the defining division.
    #[test]
    fn discard_matches_division() {
        for n in [39usize, 40, 63, 64, 65, 128, 200] {
            let d = ten(n);
            let half = &d >> 1usize;
            for q in [0u32, 1, 7, 1_000_000_007] {
                let base = &d * q;
                for r in [
                    BigUint::ZERO,
                    1u8.into(),
                    BigUint::from(1u8) << (n - 1),
                    &half - 1u8,
                    half.clone(),
                    &half + 1u8,
                    &d - 1u8,
                ] {
                    let c = Coeff::from(&base + &r);
                    for sticky in [false, true] {
                        let got = c.discard(n as i64, sticky);
                        let side = (&r << 1usize).cmp(&d).then(sticky.cmp(&false));
                        let inexact = sticky || r != BigUint::ZERO;
                        assert_eq!((&got.0, got.1), (&Coeff::from(BigUint::from(q)), inexact));
                        if inexact {
                            assert_eq!(got.2, side, "{n} {q} {r}");
                        }
                    }
                }
            }
        }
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
                assert_eq!(
                    from_digits(s).map(|x| x.big()),
                    BigUint::from_radix_be(s, 10),
                    "{n}"
                );
            }
        }
        assert_eq!(
            from_digits(&[]).map(|x| x.big()),
            BigUint::from_radix_be(&[], 10)
        );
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

#[cfg(test)]
mod check;
