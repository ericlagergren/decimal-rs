//! Regular continued fractions, convergents and denominator limits.
//!
//! The closest fraction under a denominator cap may lie between successive
//! convergents. Compare the candidate errors exactly and resolve ties by
//! denominator, then numerator.

use core::{cmp::Ordering, iter::FusedIterator};

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalDecompose,
    DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128,
    Fixed256, Numeric, Scaled96, Scaled128, Scaled256,
};
#[cfg(feature = "alloc")]
use crate::{BigInt, BigUint, Decimal};

/// Integral coefficients used for all bounded inputs.
type Int = Fixed256<0>;

/// Lazy regular continued fraction. The first term is the floor, even for
/// negative inputs. Subsequent terms are positive, with no trailing one
/// for nonintegers. The expansion of either zero consists of one zero.
///
/// ```
/// use numkit::{Fixed256, d64};
/// let x = "-1.25".parse::<d64>()?;
/// assert!(x.continued_fraction()?.eq([-2, 1, 3].map(Fixed256::from_i128)));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Debug)]
pub struct ContinuedFraction<I = Fixed256<0>> {
    /// Signed numerator of the remaining tail.
    n: I,
    /// Positive denominator, or zero at exhaustion.
    d: I,
}

/// Exact reduced numerator and positive denominator for each successive
/// prefix of a regular continued fraction. The final pair is the input ratio.
#[derive(Clone, Debug)]
pub struct Convergents<I = Fixed256<0>> {
    /// Unconsumed partial quotients.
    terms: ContinuedFraction<I>,
    /// Penultimate numerator and denominator, initially 0/1.
    prev: (I, I),
    /// Last numerator and denominator, initially 1/0.
    last: (I, I),
}

/// Exact rational approximations independent of the rounding context.
pub trait DecimalFraction: DecimalDecompose {
    /// Signed partial quotient type.
    type Integer;
    /// Fused iterator over individual partial quotients.
    type Terms: FusedIterator<Item = Self::Integer>;
    /// Fused iterator over reduced approximants.
    type Prefixes: FusedIterator<Item = Self::Ratio>;
    /// Canonical regular expansion.
    ///
    /// # Errors
    ///
    /// As for [`DecimalDecompose::try_to_ratio`].
    fn try_continued_fraction(&self) -> Result<Self::Terms, ConversionError>;
    /// Successive reduced rational approximations.
    ///
    /// # Errors
    ///
    /// As for [`DecimalDecompose::try_to_ratio`].
    fn try_convergents(&self) -> Result<Self::Prefixes, ConversionError>;
    /// Closest rational with denominator in `1..=max`. Ties prefer the smaller
    /// denominator, then the smaller numerator.
    ///
    /// # Errors
    ///
    /// Rejects zero bounds, nonfinite inputs and ratios outside expansion limits.
    fn try_limit_denominator(&self, max: u64) -> Result<Self::Ratio, ConversionError>;
}

/// Fixed-width integer operations for the recurrence.
mod small {
    use super::{Int, Ordering};
    use crate::{
        bounded::{Wide, greater, product_256},
        traits::integer::{divide, extend},
    };

    /// Embed a denominator or small partial quotient.
    pub(super) const fn int(x: u64) -> Int {
        Int::from_i128(x as i128)
    }

    /// Extract the low words of an integer known to fit signed 256 bits.
    const fn low(x: Wide) -> Int {
        let [a, b, c, d, ..] = x.into_limbs();
        Int::from_raw([a, b, c, d])
    }

    /// Euclidean division by a strictly positive denominator.
    pub(super) const fn floor(n: &Int, d: &Int) -> (Int, Int) {
        let n = n.fields();
        let d = d.fields().m;
        let (q, r) = divide(n.m, d);
        if !n.neg {
            (low(q), low(r))
        } else if r.bit_len() == 0 {
            (low(q.wrapping_neg()), Int::ZERO)
        } else {
            (
                low(q.wrapping_neg().wrapping_sub(Wide::ONE)),
                low(d.wrapping_sub(r)),
            )
        }
    }

    /// After the first two prefixes the numerator magnitudes grow
    /// monotonically up to the reduced input magnitude. The initial floor
    /// also fits, even when the next prefix is zero. Use two's complement modulo
    /// 2^256 so that the negative endpoint never needs a signed absolute value.
    pub(super) const fn step(a: &Int, x: &Int, y: &Int) -> Int {
        let a = a.fields();
        let x = x.fields();
        let y = y.fields();
        let ax = product_256(a.m, x.m);
        let ax = if a.neg != x.neg {
            ax.wrapping_neg()
        } else {
            ax
        };
        low(if y.neg {
            ax.wrapping_sub(y.m)
        } else {
            ax.wrapping_add(y.m)
        })
    }

    /// Zero marks the end of the expansion.
    pub(super) const fn zero(x: &Int) -> bool {
        matches!(x.raw(), [0, 0, 0, 0])
    }

    /// Convert a positive partial quotient only if it fits the budget.
    pub(super) const fn capped(a: &Int, k: u64) -> Option<u64> {
        match a.raw() {
            [v, 0, 0, 0] if v <= k => Some(v),
            _ => None,
        }
    }

    /// Compare weighted residuals. Weights are at most twice the cap.
    pub(super) const fn compare(n: &Int, q: u64, d: &Int, w: u128) -> Ordering {
        let a = product_256(n.fields().m, extend(q as u128));
        let b = product_256(d.fields().m, extend(w));
        if greater(a, b) {
            Ordering::Greater
        } else if greater(b, a) {
            Ordering::Less
        } else {
            Ordering::Equal
        }
    }

    /// Bounded denominators already use the signed public representation.
    pub(super) const fn pair(p: &Int, q: &Int) -> (Int, Int) {
        (*p, *q)
    }
}

#[cfg(feature = "alloc")]
/// Arbitrary-precision counterparts of the fixed integer primitives.
mod big {
    use num_integer::Integer;
    use num_traits::ToPrimitive;

    use super::{BigInt, BigUint, Ordering};

    /// Embed a small integer.
    pub(super) fn int(x: u64) -> BigInt {
        x.into()
    }
    /// Euclidean division.
    pub(super) fn floor(n: &BigInt, d: &BigInt) -> (BigInt, BigInt) {
        n.div_mod_floor(d)
    }
    /// Next continuant.
    pub(super) fn step(a: &BigInt, x: &BigInt, y: &BigInt) -> BigInt {
        a * x + y
    }
    /// Exhaustion test.
    pub(super) fn zero(x: &BigInt) -> bool {
        x == &BigInt::ZERO
    }
    /// Check the denominator budget without narrowing a large quotient.
    pub(super) fn capped(a: &BigInt, k: u64) -> Option<u64> {
        a.to_u64().filter(|&v| v <= k)
    }
    /// Compare weighted residuals exactly.
    pub(super) fn compare(n: &BigInt, q: u64, d: &BigInt, w: u128) -> Ordering {
        (n * q).cmp(&(d * w))
    }
    /// Match the public ratio representation.
    pub(super) fn pair(p: &BigInt, q: &BigInt) -> (BigInt, BigUint) {
        (p.clone(), q.magnitude().clone())
    }
}

impl ContinuedFraction {
    /// Expand an integer ratio directly, without a rounded decimal division.
    /// The inputs need not be coprime.
    ///
    /// # Errors
    ///
    /// A zero divisor gives [`ConversionError::DivisionByZero`]. Negative
    /// denominators give [`ConversionError::Invalid`].
    pub const fn from_ratio(n: Int, d: Int) -> Result<Self, ConversionError> {
        if small::zero(&d) {
            Err(ConversionError::DivisionByZero)
        } else if d.is_sign_negative() {
            Err(ConversionError::Invalid)
        } else {
            Ok(Self { n, d })
        }
    }
}

#[cfg(feature = "alloc")]
impl ContinuedFraction<BigInt> {
    /// Expand an arbitrary-size ratio directly, without decimal division.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor.
    pub fn from_big_ratio(n: BigInt, d: BigUint) -> Result<Self, ConversionError> {
        if d == BigUint::ZERO {
            Err(ConversionError::DivisionByZero)
        } else {
            Ok(Self { n, d: d.into() })
        }
    }
}

/// One recurrence for both integer backends. Only the bounded primitives
/// can be evaluated in constant expressions.
macro_rules! expansion {
    ($ops:ident,$i:ty,$den:ty,$($qual:tt)*) => {
        impl ContinuedFraction<$i> {
            /// Consume one partial quotient, returning None after the last one.
            pub $($qual)* fn next_term(&mut self) -> Option<$i> {
                if $ops::zero(&self.d) {
                    return None;
                }
                let (a, r) = $ops::floor(&self.n, &self.d);
                self.n = core::mem::replace(&mut self.d, r);
                Some(a)
            }

            /// Return the convergents of the remaining terms. Call this
            /// before iteration for convergents of the original ratio.
            pub $($qual)* fn convergents(self) -> Convergents<$i> {
                Convergents {
                    terms: self,
                    prev: ($ops::int(0), $ops::int(1)),
                    last: ($ops::int(1), $ops::int(0)),
                }
            }

            /// Nearest fraction to the remaining tail with denominator
            /// in `1..=max`. Ties prefer smaller denominators, then smaller numerators.
            ///
            /// # Errors
            ///
            /// Rejects an exhausted iterator or a zero bound.
            pub $($qual)* fn limit_denominator(self, max: u64) -> Result<($i, $den), ConversionError> {
                if max == 0 || $ops::zero(&self.d) {
                    return Err(ConversionError::Invalid);
                }
                Ok(self.closest(max))
            }

            /// Adjacent convergents have determinant ±1. When the next
            /// denominator exceeds max, the last convergent and the furthest
            /// admissible intermediate fraction bracket the input. Their
            /// denominators sum to more than max, excluding all interior ratios.
            $($qual)* fn closest(self, max: u64) -> ($i, $den) {
                let (mut p, mut r) = $ops::floor(&self.n, &self.d);
                let mut n = self.d;
                let mut prev = $ops::int(1);
                let (mut q, mut old) = (1u64, 0u64);
                while !$ops::zero(&r) {
                    let k = (max - old) / q;
                    let (a, rem) = $ops::floor(&n, &r);
                    let Some(t) = $ops::capped(&a, k) else {
                        let bound = old + k * q;
                        // The absolute errors, up to the same factor, are
                        // r/q and (n-k*r)/bound. Compare without division.
                        let cmp = $ops::compare(&n, q, &r, bound as u128 + (k * q) as u128);
                        if matches!(cmp, Ordering::Less)
                            || (matches!(cmp, Ordering::Equal) && bound < q)
                        {
                            let alt = $ops::step(&$ops::int(k), &p, &prev);
                            return $ops::pair(&alt, &$ops::int(bound));
                        }
                        break;
                    };
                    let next = $ops::step(&a, &p, &prev);
                    prev = p;
                    p = next;
                    (old, q) = (q, old + t * q);
                    n = r;
                    r = rem;
                }
                $ops::pair(&p, &$ops::int(q))
            }
        }

        impl Convergents<$i> {
            /// Advance one prefix. No decimal rounding occurs.
            #[allow(clippy::question_mark, reason = "the shared const implementation cannot use ? on the MSRV")]
            pub $($qual)* fn next_ratio(&mut self) -> Option<($i, $den)> {
                let Some(a) = self.terms.next_term() else { return None };
                let p = $ops::step(&a, &self.last.0, &self.prev.0);
                let q = $ops::step(&a, &self.last.1, &self.prev.1);
                self.prev = core::mem::replace(&mut self.last, (p, q));
                Some($ops::pair(&self.last.0, &self.last.1))
            }
        }
        impl Iterator for ContinuedFraction<$i> {
            type Item = $i;
            fn next(&mut self) -> Option<Self::Item> {
                self.next_term()
            }
        }
        impl FusedIterator for ContinuedFraction<$i> {}
        impl Iterator for Convergents<$i> {
            type Item = ($i, $den);
            fn next(&mut self) -> Option<Self::Item> {
                self.next_ratio()
            }
        }
        impl FusedIterator for Convergents<$i> {}
    };
}
expansion!(small, Int, Int, const);
#[cfg(feature = "alloc")]
expansion!(big, BigInt, BigUint,);

/// Forward the same operations to generic callers.
macro_rules! forward {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $i:ty) => {
        impl$(<$(const $s:i16),+>)? DecimalFraction for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            type Integer = $i;
            type Terms = ContinuedFraction<$i>;
            type Prefixes = Convergents<$i>;
            fn try_continued_fraction(
                &self,
            ) -> Result<ContinuedFraction<$i>, ConversionError> {
                self.continued_fraction()
            }
            fn try_convergents(&self) -> Result<Convergents<$i>, ConversionError> {
                self.convergents()
            }
            fn try_limit_denominator(&self, max: u64) -> Result<Self::Ratio, ConversionError> {
                self.limit_denominator(max)
            }
        }
    };
}

/// Preserve the exact decomposition limits of each storage format.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Expand the exact value into regular continued fraction terms.
            ///
            /// # Errors
            ///
            /// As for [`Self::to_ratio`].
            pub const fn continued_fraction(&self) -> Result<ContinuedFraction, ConversionError> {
                match self.to_ratio() {
                    Ok((n, d)) => Ok(ContinuedFraction { n, d }),
                    Err(e) => Err(e),
                }
            }
            /// Iterate over exact convergents, ending at [`Self::to_ratio`].
            ///
            /// # Errors
            ///
            /// As for [`Self::to_ratio`].
            pub const fn convergents(&self) -> Result<Convergents, ConversionError> {
                match self.continued_fraction() {
                    Ok(x) => Ok(x.convergents()),
                    Err(e) => Err(e),
                }
            }
            /// Find the nearest reduced fraction with positive denominator at
            /// most `max`. Ties favor smaller denominators, then smaller numerators.
            ///
            /// # Errors
            ///
            /// Returns [`ConversionError::Invalid`] for zero bounds. Otherwise
            /// the limits of [`Self::to_ratio`] apply, except for tiny inputs
            /// whose closest fraction is known to be zero.
            pub const fn limit_denominator(
                &self,
                max: u64,
            ) -> Result<(Int, Int), ConversionError> {
                if max == 0 {
                    return Err(ConversionError::Invalid);
                }
                if let Some(v) = self.finite_value() {
                    // 10^-20 < 1/(2*u64::MAX).
                    if v.adjusted() < -20 {
                        return Ok((Int::ZERO, small::int(1)));
                    }
                }
                match self.continued_fraction() {
                    Ok(x) => Ok(x.closest(max)),
                    Err(e) => Err(e),
                }
            }
        }
        forward!($t$(<$($s),+>)? $(where $prec)?, Int);
    };
}
crate::traits::decompose::formats!(bounded);

#[cfg(feature = "alloc")]
forward!(Decimal, BigInt);

#[cfg(feature = "alloc")]
impl Decimal {
    /// Expand the exact value into signed integer partial quotients.
    ///
    /// # Errors
    ///
    /// As for [`Self::to_ratio`].
    pub fn continued_fraction(&self) -> Result<ContinuedFraction<BigInt>, ConversionError> {
        let (n, d) = self.to_ratio()?;
        Ok(ContinuedFraction { n, d: d.into() })
    }
    /// Iterate over exact convergents, ending at [`Self::to_ratio`].
    ///
    /// # Errors
    ///
    /// As for [`Self::to_ratio`].
    pub fn convergents(&self) -> Result<Convergents<BigInt>, ConversionError> {
        Ok(self.continued_fraction()?.convergents())
    }
    /// Nearest reduced fraction with denominator in `1..=max`, preferring
    /// smaller denominators and then smaller numerators on ties.
    ///
    /// # Errors
    ///
    /// Rejects zero bounds, nonfinite inputs and excessive expansions.
    pub fn limit_denominator(&self, max: u64) -> Result<(BigInt, BigUint), ConversionError> {
        if max == 0 {
            return Err(ConversionError::Invalid);
        }
        if self.is_finite() && self.adjusted() < -20 {
            return Ok((BigInt::ZERO, 1u8.into()));
        }
        Ok(self.continued_fraction()?.closest(max))
    }
}
