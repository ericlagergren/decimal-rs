//! Nonnegative continued fraction recurrences, shared by both storage policies.

use super::{Wide, divide, greater};
#[cfg(feature = "alloc")]
use crate::BigUint;

/// Operations on the bounded recurrence. Prefix components are bounded by
/// the input endpoints, so 512 bits suffice for all 256-bit inputs.
mod fixed {
    use super::{Wide, divide, greater};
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
        pub(super) $($q)* fn $name(mut a:$t,mut b:$t,mut c:$t,mut d:$t)->($t,$t) {
            use $ops::{gt,qr,step,zero};
            let (mut p,mut u,mut q,mut v)=($one,$zero,$zero,$one);
            loop {
                let (x,r)=qr(&a,&b);
                let (y,s)=qr(&c,&d);
                if zero(&r)||gt(&y,&x) {
                    let k=if zero(&r){x}else{step(&$one,&x,&$one)};
                    return (step(&k,&p,&u),step(&k,&q,&v));
                }
                (p,u)=(step(&x,&p,&u),p);
                (q,v)=(step(&x,&q,&v),q);
                (a,b,c,d)=(d,s,b,r);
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
