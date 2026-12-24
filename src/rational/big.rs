//! Allocation-backed rationals with independently promoted components.
use core::{
    cmp::Ordering,
    ops::{Add, Mul, Neg, Sub},
};

use num_bigint::Sign;
use num_integer::Integer;

use crate::{BigInt, BigUint, Coeff, ConversionError, Small, cancel};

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

/// Divide by a known factor without promoting a compact pair.
fn exact(x: &Coeff, g: &Coeff) -> Coeff {
    match (x, g) {
        (_, Small(1)) => x.clone(),
        (Small(n), Small(d)) => Small(cancel::exact(*n, *d)),
        _ => (x.as_big().as_ref() / g.as_big().as_ref()).into(),
    }
}

/// Reduce two magnitudes, at least one nonzero.
fn split(a: &Coeff, b: &Coeff) -> (Coeff, Coeff, Coeff) {
    if let (Small(x), Small(y)) = (a, b) {
        let (p, q, g) = cancel::cancel(*x, *y);
        return (Small(p), Small(q), Small(g));
    }
    if *a == Small(1) || *b == Small(1) {
        return (a.clone(), b.clone(), Small(1));
    }
    let g = a.as_big().gcd(&b.as_big()).into();
    (exact(a, &g), exact(b, &g), g)
}

/// Equal nonzero factors cancel without copying either magnitude.
fn cross(a: &Coeff, b: &Coeff) -> (Coeff, Coeff) {
    if a == b {
        return (Small(1), Small(1));
    }
    let (x, y, _) = split(a, b);
    (x, y)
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
        let (n, d, _) = split(&n.into(), &d.into());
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

    /// Scale to the least common denominator. Only factors of g can cancel.
    fn sum(&self, rhs: &Self, sub: bool) -> Self {
        let (b, d, g) = split(&self.d, &rhs.d);
        let x = self.n.mul(&d);
        let y = rhs.n.mul(&b);
        let (neg, t) = if self.neg == (rhs.neg ^ sub) {
            (self.neg, x.add(&y))
        } else if x < y {
            (!self.neg, y.sub(&x))
        } else {
            (self.neg, x.sub(&y))
        };
        if g == Small(1) {
            return Self::reduced(neg, t, b.mul(&d));
        }
        let (n, _, h) = split(&t, &g);
        Self::reduced(neg, n, b.mul(&exact(&rhs.d, &h)))
    }

    /// Cancel both cross pairs before either product.
    fn product(&self, rhs: &Self, div: bool) -> Self {
        let (n, d) = if div {
            (&rhs.d, &rhs.n)
        } else {
            (&rhs.n, &rhs.d)
        };
        let (a, d) = cross(&self.n, d);
        let (c, b) = cross(n, &self.d);
        Self::reduced(self.neg ^ rhs.neg, a.mul(&c), b.mul(&d))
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
    ($trait:ident,$method:ident,$kernel:ident,$flag:literal) => {
        impl $trait for &Rational {
            type Output = Rational;
            fn $method(self, rhs: Self) -> Rational {
                self.$kernel(rhs, $flag)
            }
        }
        impl $trait for Rational {
            type Output = Self;
            fn $method(self, rhs: Self) -> Self {
                self.$kernel(&rhs, $flag)
            }
        }
        impl $trait<&Rational> for Rational {
            type Output = Self;
            fn $method(self, rhs: &Rational) -> Self {
                self.$kernel(rhs, $flag)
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
op!(Add, add, sum, false);
op!(Sub, sub, sum, true);
op!(Mul, mul, product, false);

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
        if self.exp == 0 || self.is_zero() {
            return Ok(Rational::reduced(self.neg, self.coeff.clone(), Small(1)));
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
            crate::Decimal::raw(self.neg, self.n.clone(), 0),
            crate::Decimal::raw(false, self.d.clone(), 0),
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
                y = y * &x;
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
