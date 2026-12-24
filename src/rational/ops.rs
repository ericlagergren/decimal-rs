//! Integer powers, exact roots, and rounding without decimal conversion.

use core::cmp::Ordering;

use super::{Parts, Wide, divide, extend, greater, product_256};
use crate::{ConversionError, Rounding, bounded::last_digit};

/// Try bits from high to low. An overflowing power exceeds the target.
const fn root(n: Wide, k: u32) -> Option<Wide> {
    if n.bit_len() <= 1 || k == 1 {
        return Some(n);
    }
    if k as usize >= n.bit_len() {
        return None;
    }
    let mut bits = n.bit_len().div_ceil(k as usize);
    let mut x = Wide::ZERO;
    while bits != 0 {
        bits -= 1;
        let y = x.wrapping_add(Wide::ONE.wrapping_shl(bits));
        if let Some(p) = y.checked_pow(extend(k as u128))
            && !greater(p, n)
        {
            if !greater(n, p) {
                return Some(y);
            }
            x = y;
        }
    }
    None
}

impl Parts {
    /// A reduced ratio stays reduced under integer powers.
    pub(super) const fn power(self, k: i32) -> Result<Self, ConversionError> {
        if k < 0 && self.n.bit_len() == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        let (a, b) = if k < 0 {
            (self.d, self.n)
        } else {
            (self.n, self.d)
        };
        let e = extend(k.unsigned_abs() as u128);
        match (a.checked_pow(e), b.checked_pow(e)) {
            (Some(n), Some(d)) => Ok(Self {
                neg: self.neg && k % 2 != 0,
                n,
                d,
            }),
            _ => Err(ConversionError::Range),
        }
    }
    /// Roots exist precisely when both magnitudes have exact roots.
    pub(super) const fn root(self, k: u32) -> Result<Self, ConversionError> {
        if k == 0 || (self.neg && k.is_multiple_of(2)) {
            return Err(ConversionError::Invalid);
        }
        match (root(self.n, k), root(self.d, k)) {
            (Some(n), Some(d)) => Ok(Self {
                neg: self.neg,
                n,
                d,
            }),
            _ => Err(ConversionError::Inexact),
        }
    }
    /// The remainder after truncation, before storage checks.
    pub(super) const fn remainder(self, rhs: Self) -> Result<Self, ConversionError> {
        if rhs.n.bit_len() == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        let n = divide(product_256(self.n, rhs.d), product_256(self.d, rhs.n)).1;
        Ok(Self {
            neg: self.neg,
            n,
            d: product_256(self.d, rhs.d),
        }
        .reduced())
    }
    /// Round the quotient using the exact remainder. Doubling fits 257 bits.
    pub(super) const fn integer(self, mode: Rounding) -> Self {
        let (mut n, r) = divide(self.n, self.d);
        let twice = r.wrapping_add(r);
        let half = if greater(twice, self.d) {
            Ordering::Greater
        } else if greater(self.d, twice) {
            Ordering::Less
        } else {
            Ordering::Equal
        };
        if r.bit_len() != 0 && mode.increment(self.neg, last_digit(n), half) {
            n = n.wrapping_add(Wide::ONE);
        }
        Self {
            neg: self.neg,
            n,
            d: Wide::ONE,
        }
    }
}
