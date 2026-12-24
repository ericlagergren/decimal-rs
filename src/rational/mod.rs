//! Canonical rationals. Use unsigned magnitudes throughout so that even
//! the most negative input can cancel before the destination range check.
use core::cmp::Ordering;

use crate::{
    ConversionError,
    bounded::{Wide, greater, product_256},
    cancel,
    integer::{divide, extend, short},
};

/// Unsigned Euclidean algorithm, dropping to the machine kernel once possible.
const fn gcd(mut a: Wide, mut b: Wide) -> Wide {
    while b.bit_len() != 0 {
        if a.bit_len() <= 128 && b.bit_len() <= 128 {
            return extend(cancel::gcd(short(a), short(b)));
        }
        (a, b) = (b, divide(a, b).1);
    }
    a
}

/// Exact division by a positive common factor.
const fn exact(a: Wide, g: Wide) -> Wide {
    if g.bit_len() == 1 { a } else { divide(a, g).0 }
}

/// Two reduced factors and their positive gcd. At least one input is nonzero.
const fn split(a: Wide, b: Wide) -> (Wide, Wide, Wide) {
    if a.bit_len() <= 128 && b.bit_len() <= 128 {
        let (x, y, g) = cancel::cancel(short(a), short(b));
        return (extend(x), extend(y), extend(g));
    }
    let g = gcd(a, b);
    (exact(a, g), exact(b, g), g)
}

/// Widened working components. Arithmetic inputs fit a signed numerator
/// and an unsigned denominator of up to 256 bits each.
#[derive(Clone, Copy)]
struct Parts {
    /// Negative numerator, ignored at zero.
    neg: bool,
    /// Unsigned numerator magnitude.
    n: Wide,
    /// Positive denominator.
    d: Wide,
}

impl Parts {
    /// Reduce after validating a nonzero denominator.
    const fn reduced(self) -> Self {
        let (n, d, _) = split(self.n, self.d);
        Self { n, d, ..self }
    }

    /// Henrici addition. Each product is at most 2^255*(2^256-1),
    /// so even the same-sign sum fits the unsigned 512-bit workspace.
    const fn sum(self, rhs: Self, sub: bool) -> Self {
        let (b, d, g) = split(self.d, rhs.d);
        let x = product_256(self.n, d);
        let y = product_256(rhs.n, b);
        let (neg, t) = if self.neg == (rhs.neg ^ sub) {
            (self.neg, x.wrapping_add(y))
        } else if greater(y, x) {
            (!self.neg, y.wrapping_sub(x))
        } else {
            (self.neg, x.wrapping_sub(y))
        };
        // Only factors of the original denominator gcd can survive.
        let h = if g.bit_len() == 1 { g } else { gcd(t, g) };
        Self {
            neg,
            n: exact(t, h),
            d: product_256(b, exact(rhs.d, h)),
        }
    }

    /// Cross-cancel before multiplication. Division swaps the right components.
    const fn product(self, rhs: Self, div: bool) -> Self {
        let (n, d) = if div { (rhs.d, rhs.n) } else { (rhs.n, rhs.d) };
        let (a, d, _) = split(self.n, d);
        let (c, b, _) = split(n, self.d);
        Self {
            neg: self.neg ^ rhs.neg,
            n: product_256(a, c),
            d: product_256(b, d),
        }
    }

    /// Compare exact cross products without subtraction or narrowing.
    const fn compare(self, other: Self) -> Ordering {
        if self.neg != other.neg {
            return if self.neg {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let a = product_256(self.n, other.d);
        let b = product_256(other.n, self.d);
        let cmp = if greater(a, b) {
            Ordering::Greater
        } else if greater(b, a) {
            Ordering::Less
        } else {
            Ordering::Equal
        };
        if self.neg { cmp.reverse() } else { cmp }
    }
}

/// Implement the same checked API on each storage format.
macro_rules! arithmetic {
    ($name:ident,$i:ty,$u:ty) => {
        impl $name {
            /// Signed numerator in lowest terms.
            pub const fn numerator(self) -> $i {
                self.n
            }
            /// Positive denominator in lowest terms.
            pub const fn denominator(self) -> $u {
                self.d
            }
            /// Decompose without rounding.
            pub const fn into_parts(self) -> ($i, $u) {
                (self.n, self.d)
            }
            /// Whether the denominator equals one.
            pub const fn is_integer(self) -> bool {
                self.parts().d.bit_len() == 1
            }
            /// Exact sum after denominator cancellation.
            ///
            /// # Errors
            ///
            /// Returns Range if the reduced result does not fit.
            pub const fn checked_add(self, rhs: Self) -> Result<Self, ConversionError> {
                Self::fit(self.parts().sum(rhs.parts(), false))
            }
            /// Exact difference, including subtraction of a minimum numerator.
            ///
            /// # Errors
            ///
            /// Returns Range if the reduced result does not fit.
            pub const fn checked_sub(self, rhs: Self) -> Result<Self, ConversionError> {
                Self::fit(self.parts().sum(rhs.parts(), true))
            }
            /// Exact product after cross-cancellation.
            ///
            /// # Errors
            ///
            /// Returns Range if the reduced result does not fit.
            pub const fn checked_mul(self, rhs: Self) -> Result<Self, ConversionError> {
                Self::fit(self.parts().product(rhs.parts(), false))
            }
            /// Exact quotient without first storing a reciprocal.
            ///
            /// # Errors
            ///
            /// Returns DivisionByZero or Range if the reduced result does not fit.
            pub const fn checked_div(self, rhs: Self) -> Result<Self, ConversionError> {
                if rhs.parts().n.bit_len() == 0 {
                    return Err(ConversionError::DivisionByZero);
                }
                Self::fit(self.parts().product(rhs.parts(), true))
            }
            /// Exact multiplicative inverse.
            ///
            /// # Errors
            ///
            /// Returns DivisionByZero for zero or Range for overflow.
            pub const fn checked_recip(self) -> Result<Self, ConversionError> {
                Self::ONE.checked_div(self)
            }
        }
        impl Ord for $name {
            fn cmp(&self, rhs: &Self) -> Ordering {
                self.parts().compare(rhs.parts())
            }
        }
        impl PartialOrd for $name {
            fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
                Some(self.cmp(rhs))
            }
        }
    };
}

/// Primitive signed numerator and unsigned denominator storage.
macro_rules! native {
    ($name:ident,$i:ty,$u:ty) => {
        #[doc=concat!("Reduced rational with an `",stringify!($i),"` numerator and a positive `",stringify!($u),"` denominator.")]
        #[derive(Debug,Copy,Clone,Eq,PartialEq,Hash)]
        #[must_use]
        pub struct $name {
            /// Signed numerator.
            n:$i,
            /// Positive denominator.
            d:$u,
        }
        impl $name {
            /// Additive identity.
            pub const ZERO:Self=Self::from_integer(0);
            /// Multiplicative identity.
            pub const ONE:Self=Self::from_integer(1);
            /// Embed an integer exactly.
            pub const fn from_integer(n:$i)->Self {Self{n,d:1}}
            /// Reduce a ratio to canonical form.
            ///
            /// # Errors
            ///
            /// A zero denominator gives DivisionByZero.
            pub const fn new(n:$i,d:$u)->Result<Self,ConversionError> {
                if d==0 {return Err(ConversionError::DivisionByZero);}
                Self::fit(Self{n,d}.parts().reduced())
            }
            /// Widen without negating a signed minimum.
            const fn parts(self)->Parts {
                Parts{neg:self.n<0,n:extend(self.n.unsigned_abs() as u128),d:extend(self.d as u128)}
            }
            /// Check the reduced components before narrowing.
            const fn fit(x:Parts)->Result<Self,ConversionError> {
                if x.n.bit_len() > <$i>::BITS as usize || x.d.bit_len() > <$u>::BITS as usize {
                    return Err(ConversionError::Range);
                }
                let n=short(x.n);
                if n > <$i>::MAX as u128 + x.neg as u128 {return Err(ConversionError::Range);}
                Ok(Self{n:if x.neg {(n as $i).wrapping_neg()}else{n as $i},d:short(x.d) as $u})
            }
        }
        arithmetic!($name,$i,$u);
    };
}

native!(Rational64, i64, u64);
native!(Rational128, i128, u128);
