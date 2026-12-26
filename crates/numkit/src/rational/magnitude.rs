//! Inline or binary magnitudes for GCD, cancellation and exact rational arithmetic.
//! Decimal radix conversion belongs at the boundary between the two types.
use alloc::borrow::Cow;
use core::cmp::Ordering;

use num_traits::ToPrimitive;

use self::Coeff::{Large, Small};
use crate::{BigUint, coeff::wide};

/// Keep the common case entirely on the stack. Large always exceeds u128::MAX.
#[derive(Clone, Debug, Eq, PartialEq, Hash)]
pub(crate) enum Coeff {
    /// An inline coefficient, including zero.
    Small(u128),
    /// An allocated coefficient strictly greater than `u128::MAX`.
    Large(BigUint),
}

impl From<crate::Coeff> for Coeff {
    fn from(n: crate::Coeff) -> Self {
        match n {
            crate::Small(v) => Small(v),
            n => n.big().into(),
        }
    }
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

    /// Convert only promoted magnitudes to decimal words.
    pub fn decimal(&self) -> crate::Coeff {
        match self {
            Small(v) => crate::Small(*v),
            Large(n) => crate::coeff::import(n),
        }
    }

    /// Return the units digit used for parity and 05UP rounding.
    pub fn last(&self) -> u8 {
        match self {
            Small(n) => (n % 10) as u8,
            Large(n) => (n % 10u8).to_u8().unwrap_or(0),
        }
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
            (Large(n), Large(m)) => Large(wide::multiply(n, m)),
            _ => (self.big() * b.big()).into(),
        }
    }

    /// Divide by a positive magnitude, returning quotient and remainder.
    pub fn div_rem(&self, b: &Self) -> (Self, Self) {
        if let (Small(x), Small(y)) = (self, b) {
            return (Small(x / y), Small(x % y));
        }
        let (q, r) = wide::quotient(&self.as_big(), &b.as_big());
        (q.into(), r.into())
    }
}
