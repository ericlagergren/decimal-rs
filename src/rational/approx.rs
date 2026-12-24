//! Nonnegative continued fraction recurrences, shared by both storage policies.

use super::{Wide, divide, greater};
#[cfg(feature = "alloc")]
use crate::BigUint;

/// Operations on the bounded recurrence. Prefix components are bounded by
/// the input endpoints, so 512 bits suffice for all 256-bit inputs.
mod fixed {
    use super::{Wide, divide, greater};
    /// Context inputs have up to 512 bits. Weights have up to 256.
    pub(super) const fn heavier(a: &Wide, b: &Wide, c: &Wide, d: &Wide) -> bool {
        let l: ruint::aliases::U1024 = a.widening_mul(*b);
        let r: ruint::aliases::U1024 = c.widening_mul(*d);
        r.checked_sub(l).is_none()
    }
    /// Subtract a known smaller or equal component.
    pub(super) const fn sub(a: &Wide, b: &Wide) -> Wide {
        a.wrapping_sub(*b)
    }
    /// Unsigned quotient and remainder.
    pub(super) const fn qr(a: &Wide, b: &Wide) -> (Wide, Wide) {
        divide(*a, *b)
    }
    /// Compare without narrowing.
    pub(super) const fn gt(a: &Wide, b: &Wide) -> bool {
        greater(*a, *b)
    }
    /// Zero test.
    pub(super) const fn zero(a: &Wide) -> bool {
        a.bit_len() == 0
    }
    /// Multiply and add a continuant.
    pub(super) const fn step(a: &Wide, x: &Wide, y: &Wide) -> Wide {
        a.wrapping_mul(*x).wrapping_add(*y)
    }
}

#[cfg(feature = "alloc")]
/// Exact arbitrary-precision recurrence operations.
mod big {
    use num_integer::Integer;

    use super::BigUint;
    /// Compare exact weighted residuals.
    pub(super) fn heavier(a: &BigUint, b: &BigUint, c: &BigUint, d: &BigUint) -> bool {
        a * b > c * d
    }
    /// Subtract a known smaller or equal component.
    pub(super) fn sub(a: &BigUint, b: &BigUint) -> BigUint {
        a - b
    }
    /// Unsigned quotient and remainder.
    pub(super) fn qr(a: &BigUint, b: &BigUint) -> (BigUint, BigUint) {
        a.div_rem(b)
    }
    /// Compare without narrowing.
    pub(super) fn gt(a: &BigUint, b: &BigUint) -> bool {
        a > b
    }
    /// Zero test.
    pub(super) fn zero(a: &BigUint) -> bool {
        *a == BigUint::ZERO
    }
    /// Multiply and add a continuant.
    pub(super) fn step(a: &BigUint, x: &BigUint, y: &BigUint) -> BigUint {
        a * x + y
    }
}

/// Consume the common prefix until a closed interval contains an integer.
/// Taking reciprocal tails reverses the two endpoints.
macro_rules! simplest {
    ($name:ident,$ops:ident,$t:ty,$one:expr,$zero:expr,$($q:tt)*)=>{
        /// Minimum denominator, then minimum numerator magnitude.
        pub(super) $($q)* fn $name(mut a: $t, mut b: $t, mut c: $t, mut d: $t) -> ($t, $t) {
            use $ops::{gt, qr, step, zero};
            let (mut p, mut u, mut q, mut v) = ($one, $zero, $zero, $one);
            loop {
                let (x, r) = qr(&a, &b);
                let (y, s) = qr(&c, &d);
                if zero(&r) || gt(&y, &x) {
                    let k = if zero(&r) { x } else { step(&$one, &x, &$one) };
                    return (step(&k, &p, &u), step(&k, &q, &v));
                }
                (p, u) = (step(&x, &p, &u), p);
                (q, v) = (step(&x, &q, &v), q);
                (a, b, c, d) = (d, s, b, r);
            }
        }
    };
}
simplest!(interval, fixed, Wide, Wide::ONE, Wide::ZERO, const);
#[cfg(feature = "alloc")]
simplest!(
    big_interval,
    big,
    BigUint,
    BigUint::from(1u8),
    BigUint::ZERO,
);

use super::RationalRounding;
use crate::ConversionError;

/// Cap both coordinates of each continuant. At the first clipped step
/// the two remaining neighbors exclude every admissible interior point.
/// Residual magnitudes a,b decrease throughout, even for huge quotients.
macro_rules! bounds {
    ($name:ident,$ops:ident,$t:ty,$one:expr,$zero:expr,$($q:tt)*)=>{
        /// Return magnitudes. A directed choice may have no finite candidate.
        pub(super) $($q)* fn $name(
            mut a: $t,
            mut b: $t,
            n: $t,
            d: $t,
            neg: bool,
            mode: RationalRounding,
        ) -> Result<($t, $t), ConversionError> {
            use $ops::{gt, heavier, qr, step, sub, zero};
            if zero(&d) {
                return Err(ConversionError::Invalid);
            }
            let (mut p, mut u, mut q, mut v) = ($one, $zero, $zero, $one);
            let mut lower = !neg;
            loop {
                let (mut k, r) = qr(&a, &b);
                let mut clipped = false;
                if !zero(&p) {
                    let cap = qr(&sub(&n, &u), &p).0;
                    if gt(&k, &cap) {
                        k = cap;
                        clipped = true;
                    }
                }
                if !zero(&q) {
                    let cap = qr(&sub(&d, &v), &q).0;
                    if gt(&k, &cap) {
                        k = cap;
                        clipped = true;
                    }
                }
                let x = step(&k, &p, &u);
                let y = step(&k, &q, &v);
                if clipped {
                    let candidate = match mode {
                        RationalRounding::Floor => lower,
                        RationalRounding::Ceiling => !lower,
                        RationalRounding::Nearest => {
                            let residual = sub(&a, &step(&k, &b, &$zero));
                            zero(&q)
                                || !zero(&y)
                                    && (heavier(&b, &y, &residual, &q)
                                        || (!heavier(&residual, &q, &b, &y)
                                            && (gt(&q, &y) || (!gt(&y, &q) && lower))))
                        }
                    };
                    return if candidate && zero(&y) {
                        Err(ConversionError::Range)
                    } else if candidate {
                        Ok((x, y))
                    } else if zero(&q) {
                        Err(ConversionError::Range)
                    } else {
                        Ok((p, q))
                    };
                }
                if zero(&r) {
                    return Ok((x, y));
                }
                (p, u, q, v) = (x, p, y, q);
                (a, b) = (b, r);
                lower = !lower;
            }
        }
    };
}
bounds!(bounded, fixed, Wide, Wide::ONE, Wide::ZERO, const);
#[cfg(feature = "alloc")]
bounds!(big_bounded, big, BigUint, BigUint::from(1u8), BigUint::ZERO,);
