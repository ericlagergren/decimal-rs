//! Allocation-backed rationals with independently promoted components.
use alloc::borrow::Cow;
use core::{
    cmp::Ordering,
    ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign},
};

use num_bigint::Sign;

use super::{
    karatsuba::multiply,
    magnitude::Coeff::{self, Small},
};
use crate::{BigInt, BigUint, ConversionError, cancel};

/// Canonical finite fraction. Both magnitudes up to 128 bits stay inline.
/// Use checked division to handle a zero divisor without panicking.
///
/// ```
/// use decimal::Rational;
/// let third = Rational::new(1,3)?;
/// let sixth = Rational::new(1,6)?;
/// assert_eq!(&third + &sixth, Rational::new(1,2)?);
/// # Ok::<(), decimal::ConversionError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[must_use]
pub struct Rational {
    /// False for zero.
    neg: bool,
    /// Unsigned numerator.
    n: Coeff,
    /// Positive denominator.
    d: Coeff,
}

/// Common factor of magnitudes, at least one nonzero.
fn common(a: &Coeff, b: &Coeff) -> Coeff {
    if let (Small(x), Small(y)) = (a, b) {
        return Small(cancel::gcd(*x, *y));
    }
    if *a == Small(1) || *b == Small(1) {
        return Small(1);
    }
    if let (Coeff::Large(n), Small(k)) | (Small(k), Coeff::Large(n)) = (a, b) {
        if *k == 0 {
            return Coeff::Large(n.clone());
        }
        if k.is_power_of_two() {
            let shift = n
                .trailing_zeros()
                .unwrap_or(0)
                .min(u64::from(k.trailing_zeros()));
            return Small(1u128 << shift);
        }
        if let Ok(word) = u32::try_from(*k) {
            let r = (n % word).iter_u64_digits().next().unwrap_or(0);
            return Small(cancel::gcd(*k, r as u128));
        }
    }
    super::lehmer::gcd(&a.as_big(), &b.as_big()).into()
}

/// Divide by a known non-unit factor. Keep the quotient compact.
fn quotient(x: &Coeff, g: &Coeff) -> Coeff {
    match (x, g) {
        (Small(n), Small(d)) => Small(cancel::exact(*n, *d)),
        (Coeff::Large(n), Small(d)) if d.is_power_of_two() => (n >> d.trailing_zeros()).into(),
        (Coeff::Large(n), Small(d)) if *d <= u64::MAX as u128 && n.bits() >= 512 => {
            super::cofactor::word(n, *d as u64).into()
        }
        _ => crate::coeff::wide::quotient(&x.as_big(), &g.as_big())
            .0
            .into(),
    }
}

/// Reuse an owned coefficient when the inputs were already coprime.
fn reduce(n: Coeff, d: Coeff) -> (Coeff, Coeff) {
    let g = common(&n, &d);
    if g == Small(1) {
        (n, d)
    } else {
        (quotient(&n, &g), quotient(&d, &g))
    }
}

/// Borrow uncancelled components so large inputs can feed the multiplier
/// directly. The caller handles equal magnitudes before computing a GCD.
fn cross<'a>(a: &'a Coeff, b: &'a Coeff) -> (Cow<'a, Coeff>, Cow<'a, Coeff>) {
    let g = common(a, b);
    if g == Small(1) {
        (Cow::Borrowed(a), Cow::Borrowed(b))
    } else {
        (Cow::Owned(quotient(a, &g)), Cow::Owned(quotient(b, &g)))
    }
}

/// Consume an available numerator buffer. Subtraction may demote the result.
fn combine(x: Coeff, y: &Coeff, sub: bool) -> Coeff {
    if let Coeff::Large(mut m) = x {
        match (sub, y) {
            (false, Small(n)) => m += *n,
            (true, Small(n)) => m -= *n,
            (false, Coeff::Large(n)) => m += n,
            (true, Coeff::Large(n)) => m -= n,
        }
        m.into()
    } else if sub {
        x.sub(y)
    } else {
        x.add(y)
    }
}

impl Rational {
    /// Additive identity.
    pub const ZERO: Self = Self::from_integer(0);
    /// Multiplicative identity.
    pub const ONE: Self = Self::from_integer(1);

    /// Embed a machine integer.
    pub const fn from_integer(n: i128) -> Self {
        Self {
            neg: n < 0,
            n: Small(n.unsigned_abs()),
            d: Small(1),
        }
    }

    /// Construct from machine components without allocation.
    ///
    /// # Errors
    ///
    /// Rejects a zero denominator.
    pub const fn new(n: i128, d: u128) -> Result<Self, ConversionError> {
        if d == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        let (a, b, _) = cancel::cancel(n.unsigned_abs(), d);
        Ok(Self {
            neg: n < 0,
            n: Small(a),
            d: Small(b),
        })
    }

    /// Reduce an arbitrary numerator and denominator.
    ///
    /// # Errors
    ///
    /// Rejects a zero denominator.
    pub fn from_ratio(n: BigInt, d: BigUint) -> Result<Self, ConversionError> {
        if d == BigUint::ZERO {
            return Err(ConversionError::DivisionByZero);
        }
        let (sign, n) = n.into_parts();
        let (n, d) = reduce(n.into(), d.into());
        Ok(Self {
            neg: sign == Sign::Minus,
            n,
            d,
        })
    }

    /// Signed numerator in lowest terms.
    pub fn numerator(&self) -> BigInt {
        BigInt::from_biguint(
            if self.neg { Sign::Minus } else { Sign::Plus },
            self.n.big(),
        )
    }

    /// Positive denominator.
    pub fn denominator(&self) -> BigUint {
        self.d.big()
    }

    /// Whether the value is an integer.
    pub const fn is_integer(&self) -> bool {
        matches!(self.d, Small(1))
    }

    /// Accept already-coprime components, clearing negative zero.
    fn reduced(neg: bool, n: Coeff, d: Coeff) -> Self {
        Self {
            neg: neg && n != Small(0),
            n,
            d,
        }
    }

    /// Assign a sum directly when no denominator scaling is necessary.
    fn assign_sum(&mut self, rhs: &Self, sub: bool) {
        if self.d != rhs.d {
            *self = self.sum(rhs, sub);
            return;
        }
        self.accumulate(rhs, sub);
    }

    /// Update a numerator in place with a shared denominator.
    fn accumulate(&mut self, rhs: &Self, sub: bool) {
        let x = core::mem::replace(&mut self.n, Small(0));
        let opposite = self.neg != (rhs.neg ^ sub);
        let t = if opposite && x < rhs.n {
            self.neg = !self.neg;
            rhs.n.sub(&x)
        } else {
            combine(x, &rhs.n, opposite)
        };
        let d = core::mem::replace(&mut self.d, Small(1));
        (self.n, self.d) = reduce(t, d);
        self.neg &= self.n != Small(0);
    }

    /// Scale to the least common denominator. Only factors of g can cancel.
    fn sum(&self, rhs: &Self, sub: bool) -> Self {
        if self.d == rhs.d {
            let mut out = self.clone();
            out.accumulate(rhs, sub);
            return out;
        }
        let g = common(&self.d, &rhs.d);
        let scaled;
        let (b, d) = if g == Small(1) {
            (&self.d, &rhs.d)
        } else {
            scaled = (quotient(&self.d, &g), quotient(&rhs.d, &g));
            (&scaled.0, &scaled.1)
        };
        let x = multiply(&self.n, d);
        let y = multiply(&rhs.n, b);
        let (neg, t) = if self.neg == (rhs.neg ^ sub) {
            (self.neg, combine(x, &y, false))
        } else if x < y {
            (!self.neg, combine(y, &x, true))
        } else {
            (self.neg, combine(x, &y, true))
        };
        if g == Small(1) {
            return Self::reduced(neg, t, multiply(b, d));
        }
        let h = common(&t, &g);
        if h == Small(1) {
            return Self::reduced(neg, t, multiply(b, &rhs.d));
        }
        Self::reduced(neg, quotient(&t, &h), multiply(b, &quotient(&rhs.d, &h)))
    }

    /// A shared denominator makes both cross-cancellations trivial.
    /// Inline the common word-sized case without pulling the general
    /// cancellation path into each caller.
    #[inline]
    fn product(&self, rhs: &Self, div: bool) -> Self {
        let (n, d) = if div {
            (&rhs.d, &rhs.n)
        } else {
            (&rhs.n, &rhs.d)
        };
        let neg = self.neg ^ rhs.neg;
        if let (Small(a), Small(b), Small(c), Small(e)) = (&self.n, &self.d, n, d)
            && b == e
        {
            if (*a | *b | *c) >> 64 == 0 {
                let top = (*a as u64 as u128) * (*c as u64 as u128);
                let bottom = (*b as u64 as u128) * (*b as u64 as u128);
                return Self::reduced(neg, Small(top), Small(bottom));
            }
            return Self::reduced(
                neg,
                super::karatsuba::promote(*a, *c),
                super::karatsuba::promote(*b, *b),
            );
        }
        self.product_components(n, d, neg)
    }

    /// Cancel both cross pairs unless a component is shared.
    fn product_components(&self, n: &Coeff, d: &Coeff, neg: bool) -> Self {
        // A shared row component is already coprime to both opposite
        // components. This applies after reciprocal selection too.
        if self.d == *d {
            let top = if self.n == *n {
                super::square::square(n)
            } else {
                multiply(&self.n, n)
            };
            return Self::reduced(neg, top, super::square::square(d));
        }
        if self.n == *n {
            return Self::reduced(neg, super::square::square(n), multiply(&self.d, d));
        }
        // After reciprocal selection, each matched pair cancels to one.
        // Both matches give a signed unit, including x / (-x). Neither
        // matched magnitude can be zero because it equals a denominator.
        let first = self.n == *d;
        let second = self.d == *n;
        if first && second {
            return Self::reduced(neg, Small(1), Small(1));
        }
        if first {
            let (c, b) = cross(n, &self.d);
            return Self::reduced(neg, c.into_owned(), b.into_owned());
        }
        let (a, d) = cross(&self.n, d);
        if second {
            return Self::reduced(neg, a.into_owned(), d.into_owned());
        }
        let (c, b) = cross(n, &self.d);
        Self::reduced(neg, multiply(&a, &c), multiply(&b, &d))
    }

    /// Exact quotient.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor.
    pub fn checked_div(&self, rhs: &Self) -> Result<Self, ConversionError> {
        if rhs.n == Small(0) {
            return Err(ConversionError::DivisionByZero);
        }
        Ok(self.product(rhs, true))
    }

    /// Multiplicative inverse.
    ///
    /// # Errors
    ///
    /// Rejects zero.
    pub fn checked_recip(&self) -> Result<Self, ConversionError> {
        if self.n == Small(0) {
            return Err(ConversionError::DivisionByZero);
        }
        Ok(Self {
            neg: self.neg,
            n: self.d.clone(),
            d: self.n.clone(),
        })
    }
}

impl Ord for Rational {
    fn cmp(&self, rhs: &Self) -> Ordering {
        if self.neg != rhs.neg {
            return rhs.neg.cmp(&self.neg);
        }
        let cmp = self.n.mul(&rhs.d).cmp(&rhs.n.mul(&self.d));
        if self.neg { cmp.reverse() } else { cmp }
    }
}
impl PartialOrd for Rational {
    fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
        Some(self.cmp(rhs))
    }
}
impl Neg for Rational {
    type Output = Self;
    fn neg(mut self) -> Self {
        self.neg = !self.neg && self.n != Small(0);
        self
    }
}

/// Forward owned and borrowed pairs to the same operation.
macro_rules! op {
    ($trait:ident,$method:ident,$kernel:ident,$flag:literal,$assign:ident) => {
        impl $trait for &Rational {
            type Output = Rational;
            fn $method(self, rhs: Self) -> Rational {
                self.$kernel(rhs, $flag)
            }
        }
        impl $trait for Rational {
            type Output = Self;
            fn $method(mut self, rhs: Self) -> Self {
                self.$assign(&rhs);
                self
            }
        }
        impl $trait<&Rational> for Rational {
            type Output = Self;
            fn $method(mut self, rhs: &Rational) -> Self {
                self.$assign(rhs);
                self
            }
        }
        impl $trait<Rational> for &Rational {
            type Output = Rational;
            fn $method(self, rhs: Rational) -> Rational {
                self.$kernel(&rhs, $flag)
            }
        }
    };
}
op!(Add, add, sum, false, add_assign);
op!(Sub, sub, sum, true, sub_assign);
op!(Mul, mul, product, false, mul_assign);

impl AddAssign<&Self> for Rational {
    fn add_assign(&mut self, rhs: &Self) {
        self.assign_sum(rhs, false);
    }
}
impl SubAssign<&Self> for Rational {
    fn sub_assign(&mut self, rhs: &Self) {
        self.assign_sum(rhs, true);
    }
}
impl MulAssign<&Self> for Rational {
    fn mul_assign(&mut self, rhs: &Self) {
        *self = self.product(rhs, false);
    }
}

impl AddAssign for Rational {
    fn add_assign(&mut self, rhs: Self) {
        *self += &rhs;
    }
}
impl SubAssign for Rational {
    fn sub_assign(&mut self, rhs: Self) {
        *self -= &rhs;
    }
}
impl MulAssign for Rational {
    fn mul_assign(&mut self, rhs: Self) {
        *self *= &rhs;
    }
}

impl crate::Decimal {
    /// Exact numerical value without a quantum or signed zero.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values and expansions beyond the decimal limit.
    pub fn to_rational(&self) -> Result<Rational, ConversionError> {
        if !self.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if self.is_zero() {
            return Ok(Rational::ZERO);
        }
        if self.exp >= 0 {
            if self.exp > crate::MAX_PRECISION as i64 {
                return Err(ConversionError::Range);
            }
            return Ok(Rational::reduced(
                self.neg,
                self.coeff.scale(self.exp as usize).into(),
                Small(1),
            ));
        }
        if self.exp >= -38
            && let crate::Small(n) = self.coeff
        {
            let (num, den) = super::decimal_ratio(n, (-self.exp) as u32);
            return Ok(Rational::reduced(self.neg, Small(num), Small(den)));
        }
        let (n, d) = self.to_ratio()?;
        let (sign, n) = n.into_parts();
        Ok(Rational::reduced(sign == Sign::Minus, n.into(), d.into()))
    }
}

impl Rational {
    /// Integers for direct division, retaining inline magnitudes.
    fn operands(&self) -> (crate::Decimal, crate::Decimal) {
        (
            crate::Decimal::raw(self.neg, self.n.decimal(), 0),
            crate::Decimal::raw(false, self.d.decimal(), 0),
        )
    }

    /// Round once according to the context and update its status.
    pub fn to_decimal(&self, cx: &mut crate::Context) -> crate::Decimal {
        let (a, b) = self.operands();
        cx.div(&a, &b)
    }

    /// Convert to an exact terminating decimal.
    ///
    /// # Errors
    ///
    /// Rejects repeating quotients and values outside the decimal limits.
    pub fn to_decimal_exact(&self) -> Result<crate::Decimal, crate::ExactDivisionError> {
        let (a, b) = self.operands();
        a.checked_div_exact(&b)
    }
}

impl Rational {
    /// Minimum denominator in a closed interval, breaking ties by magnitude.
    ///
    /// # Errors
    ///
    /// Rejects reversed endpoints.
    pub fn simplest_between(lo: &Self, hi: &Self) -> Result<Self, ConversionError> {
        if lo > hi {
            return Err(ConversionError::Invalid);
        }
        if lo.neg != hi.neg {
            return Ok(Self::ZERO);
        }
        let (a, b) = if lo.neg { (hi, lo) } else { (lo, hi) };
        let (n, d) = super::approx::big_interval(a.n.big(), a.d.big(), b.n.big(), b.d.big());
        Ok(Self::reduced(lo.neg, n.into(), d.into()))
    }

    /// Exact expansion, starting at the mathematical floor.
    ///
    /// # Errors
    ///
    /// Forwards denominator validation from the ratio iterator.
    pub fn continued_fraction(&self) -> Result<crate::ContinuedFraction<BigInt>, ConversionError> {
        crate::ContinuedFraction::from_big_ratio(self.numerator(), self.denominator())
    }

    /// Successive reduced prefixes of the exact expansion.
    ///
    /// # Errors
    ///
    /// Forwards denominator validation from the ratio iterator.
    pub fn convergents(&self) -> Result<crate::Convergents<BigInt>, ConversionError> {
        Ok(self.continued_fraction()?.convergents())
    }

    /// Closest fraction under a positive denominator cap.
    ///
    /// # Errors
    ///
    /// Rejects a zero cap.
    pub fn limit_denominator(&self, max: u64) -> Result<Self, ConversionError> {
        let (n, d) = self.continued_fraction()?.limit_denominator(max)?;
        Self::from_ratio(n, d)
    }
}

/// A cap larger than the input component cannot exclude a prefix.
/// Avoid constructing enormous powers of two for loose budgets.
fn cap(x: &BigUint, bits: u32) -> BigUint {
    if x.bits() <= u64::from(bits) {
        x.clone()
    } else {
        (BigUint::from(1u8) << bits) - 1u8
    }
}

impl Rational {
    /// Limit absolute numerator and denominator bit lengths, excluding the sign.
    ///
    /// # Errors
    ///
    /// Rejects zero bit counts and directions with no admissible value.
    pub fn limit_bits(
        &self,
        n: u32,
        d: u32,
        mode: crate::RationalRounding,
    ) -> Result<Self, ConversionError> {
        if n == 0 || d == 0 {
            return Err(ConversionError::Invalid);
        }
        let (a, b) = (self.n.big(), self.d.big());
        let (p, q) = (cap(&a, n), cap(&b, d));
        let (x, y) = super::approx::big_bounded(a, b, p, q, self.neg, mode)?;
        Ok(Self::reduced(self.neg, x.into(), y.into()))
    }

    /// Directed or nearest approximation under a denominator cap.
    ///
    /// # Errors
    ///
    /// Rejects a zero bound.
    pub fn limit_denominator_round(
        &self,
        max: u64,
        mode: crate::RationalRounding,
    ) -> Result<Self, ConversionError> {
        let (x, y) = super::approx::big_bounded(
            self.n.big(),
            self.d.big(),
            self.n.big(),
            max.into(),
            self.neg,
            mode,
        )?;
        Ok(Self::reduced(self.neg, x.into(), y.into()))
    }
}

/// Keep exact roots of compact integers in the shared bounded implementation.
fn root(x: &Coeff, k: u32) -> Result<Coeff, ConversionError> {
    if let Small(n) = x {
        let value = super::Parts {
            neg: false,
            n: super::extend(*n),
            d: super::Wide::ONE,
        };
        return Ok(Small(super::short(value.root(k)?.n)));
    }
    let a = x.as_big();
    if u64::from(k) >= a.bits() {
        return Err(ConversionError::Inexact);
    }
    let y = a.nth_root(k);
    if y.pow(k) != *a {
        return Err(ConversionError::Inexact);
    }
    Ok(y.into())
}

impl Rational {
    /// Raise to a signed integer power by repeated squaring. Zero to zero is one.
    ///
    /// # Errors
    ///
    /// Rejects negative powers of zero.
    pub fn checked_powi(&self, k: i32) -> Result<Self, ConversionError> {
        let mut x = if k < 0 {
            self.checked_recip()?
        } else {
            self.clone()
        };
        let mut e = k.unsigned_abs();
        let mut y = Self::ONE;
        while e != 0 {
            if e & 1 != 0 {
                y *= &x;
            }
            e >>= 1;
            if e != 0 {
                x = Self::reduced(false, x.n.mul(&x.n), x.d.mul(&x.d));
            }
        }
        Ok(y)
    }

    /// Exact real root of a positive degree.
    ///
    /// # Errors
    ///
    /// Rejects zero degrees, even roots of negatives and irrational results.
    pub fn nth_root_exact(&self, k: u32) -> Result<Self, ConversionError> {
        if k == 0 || (self.neg && k.is_multiple_of(2)) {
            return Err(ConversionError::Invalid);
        }
        Ok(Self::reduced(
            self.neg,
            root(&self.n, k)?,
            root(&self.d, k)?,
        ))
    }

    /// Exact square root.
    ///
    /// # Errors
    ///
    /// Rejects negative inputs and irrational results.
    pub fn sqrt_exact(&self) -> Result<Self, ConversionError> {
        self.nth_root_exact(2)
    }

    /// Exact cube root.
    ///
    /// # Errors
    ///
    /// Rejects irrational results.
    pub fn cbrt_exact(&self) -> Result<Self, ConversionError> {
        self.nth_root_exact(3)
    }

    /// Signed remainder after truncating division.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor.
    pub fn checked_rem(&self, rhs: &Self) -> Result<Self, ConversionError> {
        let q = self.checked_div(rhs)?;
        Ok(self - q.trunc() * rhs)
    }

    /// Round to an integer with an exact midpoint comparison.
    pub fn round(&self, mode: crate::Rounding) -> Self {
        let (mut n, r) = self.n.div_rem(&self.d);
        if r != Small(0) && mode.increment(self.neg, n.last(), r.add(&r).cmp(&self.d)) {
            n = n.add(&Small(1));
        }
        Self::reduced(self.neg, n, Small(1))
    }
    /// Greatest integer at or below this value.
    pub fn floor(&self) -> Self {
        self.round(crate::Rounding::Floor)
    }
    /// Least integer at or above this value.
    pub fn ceil(&self) -> Self {
        self.round(crate::Rounding::Ceiling)
    }
    /// Integral part toward zero.
    pub fn trunc(&self) -> Self {
        self.round(crate::Rounding::Down)
    }
    /// Signed fractional part.
    pub fn fract(&self) -> Self {
        self - self.trunc()
    }
}
