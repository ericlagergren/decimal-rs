//! Reduced fractions with a signed numerator and a positive denominator.
//!
//! Work on unsigned magnitudes so the signed minimum survives negation during
//! cancellation. Reduce before testing whether the result fits. A separate
//! context permits explicit approximation under component bit limits. The
//! allocation-backed type can promote each component independently.
use core::cmp::Ordering;

use crate::{
    ConversionError, Fixed256,
    bounded::{Wide, div_small, greater, product_128, product_256},
    cancel, limbs,
    traits::integer::{divide, extend, short},
};

/// Dispatch short divisors to limb division. For two large operands,
/// extract powers of two and subtract odd parts until both fit u128.
const fn gcd(mut a: Wide, mut b: Wide) -> Wide {
    if a.bit_len() == 0 {
        return b;
    }
    if b.bit_len() == 0 {
        return a;
    }
    if a.bit_len() <= 128 && b.bit_len() <= 128 {
        return extend(cancel::gcd(short(a), short(b)));
    }
    if a.bit_len() < b.bit_len() {
        (a, b) = (b, a);
    }
    if b.bit_len() <= 64 {
        let v = short(b) as u64;
        let r = div_small(a, v).1;
        return extend(cancel::gcd(v as u128, r as u128));
    }
    let (x, y) = (a.trailing_zeros(), b.trailing_zeros());
    let shift = if x < y { x } else { y };
    a = a.wrapping_shr(x);
    b = b.wrapping_shr(y);
    let g = if a.bit_len() <= 256 && b.bit_len() <= 256 {
        binary::odd(a, b)
    } else {
        odd(a, b)
    };
    g.wrapping_shl(shift)
}

mod binary;

/// Scalar fallback for positive odd magnitudes, including 512-bit sums.
const fn odd(mut a: Wide, mut b: Wide) -> Wide {
    loop {
        if a.bit_len() <= 128 && b.bit_len() <= 128 {
            return extend(cancel::gcd(short(a), short(b)));
        }
        if greater(b, a) {
            (a, b) = (b, a);
        }
        a = a.wrapping_sub(b);
        if a.bit_len() == 0 {
            return b;
        }
        a = a.wrapping_shr(a.trailing_zeros());
    }
}

/// Exact division by a positive common factor.
const fn exact(a: Wide, g: Wide) -> Wide {
    if g.bit_len() == 1 {
        a
    } else if g.bit_len() <= 64 {
        div_small(a, short(g) as u64).0
    } else {
        divide(a, g).0
    }
}

/// Extract a component known to fit the four-word inline range.
const fn four(x: Wide) -> [u64; 4] {
    debug_assert!(x.bit_len() <= 256);
    let [a, b, c, d, ..] = x.into_limbs();
    [a, b, c, d]
}

/// Both cofactors have at most four limbs. Use the fixed-width kernel
/// so each product needs exactly sixteen single-word multiplies.
#[inline]
const fn component_product(a: Wide, b: Wide) -> Wide {
    let ([a, b, c, d], [e, f, g, h]) = limbs::mul(four(a), four(b));
    Wide::from_limbs([a, b, c, d, e, f, g, h])
}

/// Divide a four-word magnitude by a known odd factor using its inverse.
const fn cofactor(x: Wide, d: u64, v: u64) -> Wide {
    let ([a, b, c, d], carry) = limbs::quotient_odd(four(x), d, v);
    debug_assert!(carry == 0);
    Wide::from_limbs([a, b, c, d, 0, 0, 0, 0])
}

/// Cancel only the factors of g left in a 512-bit sum. After stripping
/// common powers of two, d is odd and d*q = t + carry*2^512.
/// Hence gcd(t,d) = gcd(carry,d). If carry is zero the quotient is
/// already available. The denominator fits four limbs throughout.
const fn finish_sum(t: Wide, rhs: Wide, g: Wide) -> (Wide, Wide) {
    if g.bit_len() == 1 {
        return (t, rhs);
    }
    if g.bit_len() > 64 {
        let h = gcd(t, g);
        return (exact(t, h), exact(rhs, h));
    }
    let word = short(g) as u64;
    let shift = word.trailing_zeros();
    let common = (word | short(t) as u64).trailing_zeros();
    let d = word >> shift;
    let t = t.wrapping_shr(common as usize);
    let rhs = rhs.wrapping_shr(common as usize);
    if d == 1 {
        return (t, rhs);
    }
    let v = limbs::inverse_odd(d);
    let (q, carry) = limbs::quotient_odd(t.into_limbs(), d, v);
    if carry == 0 {
        return (Wide::from_limbs(q), cofactor(rhs, d, v));
    }
    let h = cancel::word(carry, d);
    if h == 1 {
        return (t, rhs);
    }
    let inv = limbs::inverse_odd(h);
    let (q, r) = limbs::quotient_odd(t.into_limbs(), h, inv);
    debug_assert!(r == 0);
    (Wide::from_limbs(q), cofactor(rhs, h, inv))
}

/// Two reduced factors and their positive gcd. At least one input is nonzero.
const fn split(a: Wide, b: Wide) -> (Wide, Wide, Wide) {
    if a.bit_len() <= 128 && b.bit_len() <= 128 {
        let (x, y, g) = cancel::cancel(short(a), short(b));
        return (extend(x), extend(y), extend(g));
    }
    if a.wrapping_sub(b).bit_len() == 0 {
        return (Wide::ONE, Wide::ONE, a);
    }
    let g = gcd(a, b);
    if g.bit_len() == 1 {
        return (a, b, g);
    }
    // Parsing and rational remainders may reduce a full 512-bit pair.
    if g.bit_len() <= 64 && a.bit_len() <= 256 && b.bit_len() <= 256 {
        let word = short(g) as u64;
        let shift = word.trailing_zeros();
        let d = word >> shift;
        let a = a.wrapping_shr(shift as usize);
        let b = b.wrapping_shr(shift as usize);
        if d == 1 {
            return (a, b, g);
        }
        let inv = limbs::inverse_odd(d);
        return (cofactor(a, d, inv), cofactor(b, d, inv), g);
    }
    (exact(a, g), exact(b, g), g)
}

/// Widened working components. Both input magnitudes fit 256 bits.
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
        self.carrying_sum(rhs, sub).0
    }

    /// Full unsigned numerators can carry into bit 512. In that case
    /// the denominator gcd is one and no further reduction is possible.
    const fn carrying_sum(self, rhs: Self, sub: bool) -> (Self, bool) {
        let (b, d, g) = split(self.d, rhs.d);
        let x = component_product(self.n, d);
        let y = component_product(rhs.n, b);
        let (neg, t, carry) = if self.neg == (rhs.neg ^ sub) {
            let t = x.wrapping_add(y);
            (self.neg, t, greater(x, t))
        } else if greater(y, x) {
            (!self.neg, y.wrapping_sub(x), false)
        } else {
            (self.neg, x.wrapping_sub(y), false)
        };
        debug_assert!(!carry || g.bit_len() == 1);
        // Only factors of the original denominator gcd can survive.
        let (n, factor) = finish_sum(t, rhs.d, g);
        (
            Self {
                neg,
                n,
                d: component_product(b, factor),
            },
            carry,
        )
    }

    /// Cross-cancel before multiplication. Division swaps the right components.
    const fn product(self, rhs: Self, div: bool) -> Self {
        let (n, d) = if div { (rhs.d, rhs.n) } else { (rhs.n, rhs.d) };
        if self.d.wrapping_sub(d).bit_len() == 0 {
            return Self {
                neg: self.neg ^ rhs.neg,
                n: component_product(self.n, n),
                d: component_product(d, d),
            };
        }
        let (a, d, _) = split(self.n, d);
        let (c, b, _) = split(n, self.d);
        Self {
            neg: self.neg ^ rhs.neg,
            n: component_product(a, c),
            d: component_product(b, d),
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
        let a = component_product(self.n, other.d);
        let b = component_product(other.n, self.d);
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
            /// Simplest value in the closed interval. Minimize denominator,
            /// then absolute numerator.
            ///
            /// # Errors
            ///
            /// Rejects reversed endpoints.
            pub const fn simplest_between(lo: Self, hi: Self) -> Result<Self, ConversionError> {
                match lo.parts().simplest(hi.parts()) {
                    Ok(p) => Self::fit(p),
                    Err(e) => Err(e),
                }
            }

            /// Expand exactly using the signed 256-bit term iterator.
            ///
            /// # Errors
            ///
            /// Rejects denominators exceeding the iterator's signed range.
            pub const fn continued_fraction(
                self,
            ) -> Result<crate::ContinuedFraction, ConversionError> {
                let x = self.parts();
                match (Fixed256::narrow(x.n, x.neg), Fixed256::narrow(x.d, false)) {
                    (Ok(n), Ok(d)) => crate::ContinuedFraction::from_ratio(n, d),
                    _ => Err(ConversionError::Range),
                }
            }

            /// Iterate over reduced convergents.
            ///
            /// # Errors
            ///
            /// Same component limits as continued_fraction.
            pub const fn convergents(self) -> Result<crate::Convergents, ConversionError> {
                match self.continued_fraction() {
                    Ok(x) => Ok(x.convergents()),
                    Err(e) => Err(e),
                }
            }

            /// Nearest fraction under a denominator cap.
            ///
            /// # Errors
            ///
            /// Rejects a zero cap.
            pub const fn limit_denominator(self, max: u64) -> Result<Self, ConversionError> {
                self.limit_denominator_round(max, RationalRounding::Nearest)
            }

            /// Directed or nearest approximation with denominator at most max.
            ///
            /// # Errors
            ///
            /// Rejects zero caps.
            pub const fn limit_denominator_round(
                self,
                max: u64,
                mode: RationalRounding,
            ) -> Result<Self, ConversionError> {
                let p = self.parts();
                match p.bounded(mask(256), extend(max as u128), mode) {
                    Ok(x) => Self::fit(x),
                    Err(e) => Err(e),
                }
            }

            /// Limit the bit lengths of the absolute numerator and denominator.
            ///
            /// # Errors
            ///
            /// Rejects zero bit counts or an impossible direction.
            pub const fn limit_bits(
                self,
                n: u32,
                d: u32,
                mode: RationalRounding,
            ) -> Result<Self, ConversionError> {
                if n == 0 || d == 0 {
                    return Err(ConversionError::Invalid);
                }
                match self.parts().bounded(mask(n), mask(d), mode) {
                    Ok(x) => Self::fit(x),
                    Err(e) => Err(e),
                }
            }
            /// Raise to a signed integer power. The zeroth power is one.
            ///
            /// # Errors
            ///
            /// Rejects negative powers of zero and overflow.
            pub const fn checked_powi(self, k: i32) -> Result<Self, ConversionError> {
                match self.parts().power(k) {
                    Ok(x) => Self::fit(x),
                    Err(e) => Err(e),
                }
            }

            /// Exact real root of positive degree.
            ///
            /// # Errors
            ///
            /// Rejects invalid degrees, even roots of negatives and irrational results.
            pub const fn nth_root_exact(self, k: u32) -> Result<Self, ConversionError> {
                match self.parts().root(k) {
                    Ok(x) => Self::fit(x),
                    Err(e) => Err(e),
                }
            }

            /// Exact nonnegative square root.
            ///
            /// # Errors
            ///
            /// Rejects negative inputs and irrational results.
            pub const fn sqrt_exact(self) -> Result<Self, ConversionError> {
                self.nth_root_exact(2)
            }

            /// Exact signed cube root.
            ///
            /// # Errors
            ///
            /// Rejects irrational results.
            pub const fn cbrt_exact(self) -> Result<Self, ConversionError> {
                self.nth_root_exact(3)
            }

            /// Remainder after truncating division.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor and overflow of the reduced remainder.
            pub const fn checked_rem(self, rhs: Self) -> Result<Self, ConversionError> {
                match self.parts().remainder(rhs.parts()) {
                    Ok(x) => Self::fit(x),
                    Err(e) => Err(e),
                }
            }

            /// Round to an integral rational according to the given mode.
            pub const fn round(self, mode: crate::Rounding) -> Self {
                // Rounding cannot exceed the magnitude of the input numerator.
                let x = self.parts().integer(mode);
                Self::from_integer(Self::signed(x.n, x.neg))
            }

            /// Greatest integer at or below the value.
            pub const fn floor(self) -> Self {
                self.round(crate::Rounding::Floor)
            }
            /// Least integer at or above the value.
            pub const fn ceil(self) -> Self {
                self.round(crate::Rounding::Ceiling)
            }
            /// Integral part toward zero.
            pub const fn trunc(self) -> Self {
                self.round(crate::Rounding::Down)
            }
            /// Signed fractional part.
            pub const fn fract(self) -> Self {
                let x = self.parts();
                let r = divide(x.n, x.d).1;
                if r.bit_len() == 0 {
                    return Self::ZERO;
                }
                // gcd(n % d,d) = gcd(n,d).
                Self {
                    n: Self::signed(r, x.neg),
                    ..self
                }
            }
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
            /// Apply the approximation policy to the full intermediate.
            const fn finish(
                x: Parts,
                cx: RationalContext,
            ) -> Result<(Self, crate::Status), ConversionError> {
                match cx.finish(x, <$u as Width>::BITS) {
                    Ok((p, status)) => match Self::fit(p) {
                        Ok(y) => Ok((y, status)),
                        Err(e) => Err(e),
                    },
                    Err(e) => Err(e),
                }
            }

            /// Add and round once, even if the exact sum exceeds storage.
            ///
            /// # Errors
            ///
            /// Rejects an impossible direction.
            pub const fn add_round(
                self,
                rhs: Self,
                cx: RationalContext,
            ) -> Result<(Self, crate::Status), ConversionError> {
                Self::finish(self.sum_parts(rhs, false), cx)
            }
            /// Subtract and round once.
            ///
            /// # Errors
            ///
            /// Rejects an impossible direction.
            pub const fn sub_round(
                self,
                rhs: Self,
                cx: RationalContext,
            ) -> Result<(Self, crate::Status), ConversionError> {
                Self::finish(self.sum_parts(rhs, true), cx)
            }
            /// Multiply and round once.
            ///
            /// # Errors
            ///
            /// Rejects an impossible direction.
            pub const fn mul_round(
                self,
                rhs: Self,
                cx: RationalContext,
            ) -> Result<(Self, crate::Status), ConversionError> {
                Self::finish(self.product_parts(rhs, false), cx)
            }
            /// Divide and round once.
            ///
            /// # Errors
            ///
            /// Rejects a zero divisor or an impossible direction.
            pub const fn div_round(
                self,
                rhs: Self,
                cx: RationalContext,
            ) -> Result<(Self, crate::Status), ConversionError> {
                if rhs.parts().n.bit_len() == 0 {
                    return Err(ConversionError::DivisionByZero);
                }
                Self::finish(self.product_parts(rhs, true), cx)
            }
            /// Exact sum after denominator cancellation.
            ///
            /// # Errors
            ///
            /// Returns Range if the reduced result does not fit.
            pub const fn checked_add(self, rhs: Self) -> Result<Self, ConversionError> {
                self.sum_exact(rhs, false)
            }
            /// Exact difference, including subtraction of a minimum numerator.
            ///
            /// # Errors
            ///
            /// Returns Range if the reduced result does not fit.
            pub const fn checked_sub(self, rhs: Self) -> Result<Self, ConversionError> {
                self.sum_exact(rhs, true)
            }
            /// Exact product after cross-cancellation.
            ///
            /// # Errors
            ///
            /// Returns Range if the reduced result does not fit.
            pub const fn checked_mul(self, rhs: Self) -> Result<Self, ConversionError> {
                Self::fit(self.product_parts(rhs, false))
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
                if self.same(rhs) {
                    return Ok(Self::ONE);
                }
                Self::fit(self.product_parts(rhs, true))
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
                self.order(*rhs)
            }
        }
        impl PartialOrd for $name {
            fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
                Some(self.cmp(rhs))
            }
        }
    };
}

/// Reduce a pair of words. At least one is nonzero.
#[inline]
const fn reduce64(a: u64, b: u64) -> (u64, u64, u64) {
    let g = cancel::word(a, b);
    if g == 1 { (a, b, 1) } else { (a / g, b / g, g) }
}

/// Interleave the independent binary GCD chains of a product. When one
/// finishes, the scalar tail takes over the other. Inputs are nonzero.
#[inline]
const fn paired(mut a: u64, mut b: u64, mut c: u64, mut d: u64) -> (u64, u64) {
    let x = (a | b).trailing_zeros();
    let y = (c | d).trailing_zeros();
    a >>= a.trailing_zeros();
    b >>= b.trailing_zeros();
    c >>= c.trailing_zeros();
    d >>= d.trailing_zeros();
    while ((a | b) >= 128) & ((c | d) >= 128) {
        if (a == b) | (c == d) {
            break;
        }
        (a, b) = cancel::step(a, b);
        (c, d) = cancel::step(c, d);
    }
    (cancel::odd(a, b) << x, cancel::odd(c, d) << y)
}

/// Exact cross-cancelled product. The caller selects the reciprocal
/// first for division. Both remaining denominators are positive.
#[inline]
const fn product64(a: u64, b: u64, c: u64, d: u64) -> (u128, u128) {
    if a == 0 || c == 0 {
        return (0, 1);
    }
    let (g, h) = paired(a, d, c, b);
    let (a, d) = if g == 1 { (a, d) } else { (a / g, d / g) };
    let (c, b) = if h == 1 { (c, b) } else { (c / h, b / h) };
    (a as u128 * c as u128, b as u128 * d as u128)
}

/// Return the numerator magnitude, denominator, sign reversal and carry.
/// A carry requires coprime denominators because scaling by any non-unit
/// gcd at least halves both products. It is impossible for signed i64 inputs.
#[inline]
const fn sum64(a: u64, b: u64, c: u64, d: u64, subtract: bool) -> (u128, u128, bool, bool) {
    let (u, v, g) = if b == d { (1, 1, b) } else { reduce64(b, d) };
    let x = a as u128 * v as u128;
    let y = c as u128 * u as u128;
    let (t, flip, carry) = if subtract {
        (x.abs_diff(y), x < y, false)
    } else {
        let (t, carry) = x.overflowing_add(y);
        (t, false, carry)
    };
    if g == 1 {
        return (t, u as u128 * d as u128, flip, carry);
    }
    debug_assert!(!carry);
    let h = cancel::gcd(t, g as u128);
    (
        cancel::exact(t, h),
        u as u128 * cancel::exact(d as u128, h),
        flip,
        false,
    )
}

/// A signed word contributes at most 2^63*(2^64-1).
const fn word_sum(a: i64, b: u64, c: i64, d: u64, sub: bool) -> Parts {
    let (n, d, flip, carry) = sum64(
        a.unsigned_abs(),
        b,
        c.unsigned_abs(),
        d,
        sub ^ ((a < 0) != (c < 0)),
    );
    debug_assert!(!carry);
    Parts {
        neg: (a < 0) ^ flip,
        n: extend(n),
        d: extend(d),
    }
}

/// Little-endian words of a native integer.
const fn words(n: u128) -> [u64; 2] {
    [n as u64, (n >> 64) as u64]
}

/// Native integer from its little-endian words.
const fn join([lo, hi]: [u64; 2]) -> u128 {
    lo as u128 | (hi as u128) << 64
}

/// Cross-cancel two unsigned 128-bit pairs before widening. A shared
/// denominator is already coprime to both numerators.
const fn product128(neg: bool, a: u128, b: u128, c: u128, d: u128) -> Parts {
    let (a, b, c, d) = if b == d {
        (a, b, c, d)
    } else {
        let (a, d, _) = cancel::cancel(a, d);
        let (c, b, _) = cancel::cancel(c, b);
        (a, b, c, d)
    };
    Parts {
        neg,
        n: product_128(a, c),
        d: product_128(b, d),
    }
}

/// An exact 128-bit sum t/h over x × y before the final divisions. Checked
/// sums narrow it at once. Rounded sums need every digit.
struct Sum {
    /// Sign of a nonzero sum.
    neg: bool,
    /// Low and high half of the unreduced numerator.
    t: (u128, u128),
    /// Factor that still divides the numerator.
    h: u128,
    /// First cofactor of the denominator.
    x: u128,
    /// Second cofactor, with h already removed.
    y: u128,
}

impl Sum {
    /// Henrici addition of magnitudes. The flag reverses the second sign.
    const fn new(neg: bool, a: u128, b: u128, c: u128, d: u128, subtract: bool) -> Self {
        Self::carrying(neg, a, b, c, d, subtract).0
    }

    /// A signed fixed-width numerator is bounded by 2^127. Inline
    /// arbitrary numerators may use the full word, requiring a carry.
    const fn carrying(
        neg: bool,
        a: u128,
        b: u128,
        c: u128,
        d: u128,
        subtract: bool,
    ) -> (Self, bool) {
        let (u, v, g) = if b == d {
            (1, 1, b)
        } else {
            cancel::cancel(b, d)
        };
        let (t, flip, carry) = if (a | c | u | v) >> 63 == 0 {
            // Both products and their sum fit a signed integer.
            let (x, y) = ((a * v) as i128, (c * u) as i128);
            let t = if subtract { x - y } else { x + y };
            ((t.unsigned_abs(), 0), t < 0, false)
        } else {
            let x = limbs::mul(words(a), words(v));
            let y = limbs::mul(words(c), words(u));
            let (lo, hi, flip) = limbs::accumulate(x, y, subtract);
            let carry = !subtract && limbs::less((lo, hi), &x);
            debug_assert!(!carry || g == 1);
            ((join(lo), join(hi)), flip, carry)
        };
        // Only factors of the original denominator gcd can survive.
        let h = if g == 1 {
            1
        } else if t.1 == 0 {
            cancel::gcd(t.0, g)
        } else {
            cancel::gcd(remainder((t.0, t.1 % g), g).1, g)
        };
        (
            Self {
                neg: neg ^ flip,
                t,
                h,
                x: u,
                y: cancel::exact(d, h),
            },
            carry,
        )
    }

    /// Numerator and denominator, or None if either exceeds 128 bits.
    const fn native(&self) -> Option<(u128, u128)> {
        if self.t.1 >= self.h {
            return None;
        }
        let n = if self.t.1 == 0 {
            cancel::exact(self.t.0, self.h)
        } else {
            remainder(self.t, self.h).0
        };
        match self.x.checked_mul(self.y) {
            Some(d) => Some((n, d)),
            None => None,
        }
    }

    /// Keep all digits for a rounded result.
    const fn parts(&self) -> Parts {
        let n = if self.t.1 == 0 {
            extend(cancel::exact(self.t.0, self.h))
        } else {
            let ([a, b], [c, d]) = (words(self.t.0), words(self.t.1));
            let t = Wide::from_limbs([a, b, c, d, 0, 0, 0, 0]);
            exact(t, extend(self.h))
        };
        Parts {
            neg: self.neg,
            n,
            d: match self.x.checked_mul(self.y) {
                Some(d) => extend(d),
                None => product_128(self.x, self.y),
            },
        }
    }
}

/// Quotient and remainder of a 256-bit value by a divisor above its high half.
const fn remainder((lo, hi): (u128, u128), d: u128) -> (u128, u128) {
    let z = limbs::divide((words(lo), words(hi)), words(d));
    (join(z.quotient), join(z.rem) >> z.shift)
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
            /// Widen both components exactly before a decimal conversion.
            pub const fn widen(self) -> Rational256 {
                let d=self.d as u128;
                Rational256{n:Fixed256::from_i128(self.n as i128),d:[d as u64,(d>>64) as u64,0,0]}
            }
            /// Equality of reduced stored components.
            const fn same(self,rhs:Self)->bool { self.n==rhs.n && self.d==rhs.d }
            /// Add 128-bit magnitudes.
            const fn sum(self,rhs:Self,sub:bool)->Sum {
                let (a,c)=(self.n.unsigned_abs() as u128,rhs.n.unsigned_abs() as u128);
                let sub=sub ^ ((self.n<0) != (rhs.n<0));
                Sum::new(self.n<0,a,self.d as u128,c,rhs.d as u128,sub)
            }
            /// Select the minimum intermediate width at compile time.
            const fn sum_parts(self,rhs:Self,sub:bool)->Parts {
                if <$u>::BITS<=64 {
                    word_sum(self.n as i64,self.d as u64,rhs.n as i64,rhs.d as u64,sub)
                }else{
                    self.sum(rhs,sub).parts()
                }
            }
            /// Narrow a 128-bit sum without widening it first.
            const fn sum_exact(self,rhs:Self,sub:bool)->Result<Self,ConversionError> {
                if <$u>::BITS<=64 {
                    return Self::fit(self.sum_parts(rhs,sub));
                }
                let x=self.sum(rhs,sub);
                match x.native() {
                    Some((n,d))=>Self::narrow(x.neg,n,d),
                    None=>Err(ConversionError::Range),
                }
            }
            /// Compare cross products in the narrowest sufficient width.
            const fn order(self,rhs:Self)->Ordering {
                let (less,equal)=if <$u>::BITS<=64 {
                    // Each product is below 2^127.
                    let (x,y)=(self.n as i128*rhs.d as i128,rhs.n as i128*self.d as i128);
                    (x<y,x==y)
                } else if (self.n<0) != (rhs.n<0) || self.d==rhs.d {
                    (self.n<rhs.n,self.n==rhs.n)
                } else {
                    // Unequal denominators in lowest terms exclude equality.
                    let (a,c)=(self.n.unsigned_abs() as u128,rhs.n.unsigned_abs() as u128);
                    let (b,d)=(self.d as u128,rhs.d as u128);
                    let less=if (a|b|c|d)>>64==0 {
                        a*d<c*b
                    } else {
                        limbs::less(limbs::mul(words(a),words(d)),&limbs::mul(words(c),words(b)))
                    };
                    (less != (self.n<0),false)
                };
                if less {Ordering::Less} else if equal {Ordering::Equal} else {Ordering::Greater}
            }
            /// Check reduced magnitudes against the storage limits.
            const fn narrow(neg:bool,n:u128,d:u128)->Result<Self,ConversionError> {
                if n > <$i>::MAX as u128 + neg as u128 || d > <$u>::MAX as u128 {
                    return Err(ConversionError::Range);
                }
                let n=n as $i;
                Ok(Self{n:if neg {n.wrapping_neg()} else {n},d:d as $u})
            }
            /// Cross-cancel native magnitudes before widening the products.
            const fn product_parts(self,rhs:Self,div:bool)->Parts {
                let n=rhs.n.unsigned_abs();
                let (c,d)=if div {(rhs.d,n)} else {(n,rhs.d)};
                let neg=(self.n<0) ^ (rhs.n<0);
                if <$u>::BITS<=64 {
                    let (n,d)=product64(self.n.unsigned_abs() as u64,self.d as u64,c as u64,d as u64);
                    Parts{neg,n:extend(n),d:extend(d)}
                } else {
                    product128(neg,self.n.unsigned_abs() as u128,self.d as u128,c as u128,d as u128)
                }
            }
            /// Widen without negating a signed minimum.
            const fn parts(self)->Parts {
                Parts{neg:self.n<0,n:extend(self.n.unsigned_abs() as u128),d:extend(self.d as u128)}
            }
            /// Restore a signed numerator already known to fit.
            const fn signed(x:Wide,neg:bool)->$i {
                let n=short(x) as $i;
                if neg {n.wrapping_neg()}else{n}
            }
            /// Check the reduced components before narrowing.
            const fn fit(x:Parts)->Result<Self,ConversionError> {
                if x.n.bit_len() > <$i>::BITS as usize || x.d.bit_len() > <$u>::BITS as usize {
                    return Err(ConversionError::Range);
                }
                let n=short(x.n);
                if n > <$i>::MAX as u128 + x.neg as u128 {return Err(ConversionError::Range);}
                Ok(Self{n:Self::signed(x.n,x.neg),d:short(x.d) as $u})
            }
        }
        arithmetic!($name,$i,$u);
    };
}

native!(Rational64, i64, u64);
native!(Rational128, i128, u128);
native!(Rational32, i32, u32);

/// Reduced rational with a signed 256-bit numerator and a positive
/// 256-bit denominator stored least significant word first.
#[derive(Debug, Copy, Clone, Eq, PartialEq, Hash)]
#[must_use]
pub struct Rational256 {
    /// Signed integer numerator.
    n: Fixed256<0>,
    /// Unsigned little-endian denominator.
    d: [u64; 4],
}

impl Rational256 {
    /// Additive identity.
    pub const ZERO: Self = Self::from_integer(Fixed256::ZERO);
    /// Multiplicative identity.
    pub const ONE: Self = Self::from_integer(Fixed256::from_i128(1));
    /// Embed a signed 256-bit integer.
    pub const fn from_integer(n: Fixed256<0>) -> Self {
        Self { n, d: [1, 0, 0, 0] }
    }
    /// Decimal decomposition has already removed all common factors
    /// and validated the positive denominator.
    pub(crate) const fn from_reduced_decimal(n: Fixed256<0>, d: Fixed256<0>) -> Self {
        Self { n, d: d.raw() }
    }
    /// Reduce a signed numerator and unsigned little-endian denominator.
    ///
    /// # Errors
    ///
    /// Rejects zero denominators.
    pub const fn new(n: Fixed256<0>, d: [u64; 4]) -> Result<Self, ConversionError> {
        if matches!(d, [0, 0, 0, 0]) {
            return Err(ConversionError::DivisionByZero);
        }
        Self::fit(Self { n, d }.parts().reduced())
    }
    /// Equality of reduced stored components.
    const fn same(self, rhs: Self) -> bool {
        let [a, b, c, d] = self.n.raw();
        let [e, f, g, h] = rhs.n.raw();
        let [i, j, k, l] = self.d;
        let [m, n, o, p] = rhs.d;
        (a ^ e) | (b ^ f) | (c ^ g) | (d ^ h) | (i ^ m) | (j ^ n) | (k ^ o) | (l ^ p) == 0
    }
    /// The widest format needs the full scratch width after cancellation.
    const fn product_parts(self, rhs: Self, div: bool) -> Parts {
        self.parts().product(rhs.parts(), div)
    }

    /// Use the full intermediate width for both operations.
    const fn sum_parts(self, rhs: Self, sub: bool) -> Parts {
        self.parts().sum(rhs.parts(), sub)
    }
    /// Narrow the exact sum.
    const fn sum_exact(self, rhs: Self, sub: bool) -> Result<Self, ConversionError> {
        Self::fit(self.sum_parts(rhs, sub))
    }
    /// Compare exact cross products.
    const fn order(self, rhs: Self) -> Ordering {
        self.parts().compare(rhs.parts())
    }

    /// Expand to the shared double-width workspace.
    const fn parts(self) -> Parts {
        let [a, b, c, d] = self.d;
        Parts {
            neg: self.n.is_sign_negative(),
            n: self.n.fields().m,
            d: Wide::from_limbs([a, b, c, d, 0, 0, 0, 0]),
        }
    }
    /// Restore a signed numerator already known to fit.
    const fn signed(n: Wide, neg: bool) -> Fixed256<0> {
        let [a, b, c, d, ..] = if neg { n.wrapping_neg() } else { n }.into_limbs();
        Fixed256::from_raw([a, b, c, d])
    }
    /// Narrow only after all reductions.
    const fn fit(x: Parts) -> Result<Self, ConversionError> {
        if x.d.bit_len() > 256 {
            return Err(ConversionError::Range);
        }
        let [a, b, c, d, ..] = x.d.into_limbs();
        match Fixed256::narrow(x.n, x.neg) {
            Ok(n) => Ok(Self { n, d: [a, b, c, d] }),
            Err(e) => Err(e),
        }
    }
}
arithmetic!(Rational256, Fixed256<0>, [u64; 4]);

#[cfg(feature = "alloc")]
mod big;
#[cfg(feature = "alloc")]
mod cofactor;
#[cfg(feature = "alloc")]
mod karatsuba;
#[cfg(feature = "alloc")]
mod lehmer;
#[cfg(feature = "alloc")]
mod magnitude;
#[cfg(feature = "alloc")]
mod square;
#[cfg(feature = "alloc")]
pub use big::Rational;

impl Rational256 {
    /// Divide for a destination with this many places and digits, each
    /// including a guard digit.
    pub(crate) const fn quotient(self, places: i64, digits: i64) -> crate::bounded::Value {
        self.parts().quotient(places, digits)
    }
}

mod decimal;

mod approx;

impl Parts {
    /// Reflect a negative interval and handle a zero crossing immediately.
    const fn simplest(self, hi: Self) -> Result<Self, ConversionError> {
        if matches!(self.compare(hi), Ordering::Greater) {
            return Err(ConversionError::Invalid);
        }
        if self.neg != hi.neg {
            return Ok(Self {
                neg: false,
                n: Wide::ZERO,
                d: Wide::ONE,
            });
        }
        let (a, b) = if self.neg { (hi, self) } else { (self, hi) };
        let (n, d) = approx::interval(a.n, a.d, b.n, b.d);
        Ok(Self {
            neg: self.neg,
            n,
            d,
        })
    }
}

/// Choice among admissible reduced fractions.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum RationalRounding {
    /// Least absolute error, then smaller denominator, then smaller numerator.
    #[default]
    Nearest,
    /// Greatest admissible value at or below the input.
    Floor,
    /// Least admissible value at or above the input.
    Ceiling,
}

/// Clamp a bit limit before shifting. Both components are at most 256 bits.
const fn mask(bits: u32) -> Wide {
    let k = if bits > 256 { 256 } else { bits };
    Wide::ONE.wrapping_shl(k as usize).wrapping_sub(Wide::ONE)
}

impl Parts {
    /// Apply positive component bounds with the original sign.
    const fn bounded(
        self,
        n: Wide,
        d: Wide,
        mode: RationalRounding,
    ) -> Result<Self, ConversionError> {
        match approx::bounded(self.n, self.d, n, d, self.neg, mode) {
            Ok((n, d)) => Ok(Self {
                neg: self.neg,
                n,
                d,
            }),
            Err(e) => Err(e),
        }
    }
}
mod convert;
#[cfg(any(feature = "alloc", feature = "serde"))]
mod integrations;
mod operators;
mod ops;
#[cfg(feature = "alloc")]
mod scale;
mod text;

mod context;
pub use context::RationalContext;

/// Number of bits in an unsigned storage component.
trait Width {
    /// Includes all four limbs of a wide denominator.
    const BITS: u32;
}
impl Width for u32 {
    const BITS: u32 = u32::BITS;
}
impl Width for u64 {
    const BITS: u32 = u64::BITS;
}
impl Width for u128 {
    const BITS: u32 = u128::BITS;
}
impl Width for [u64; 4] {
    const BITS: u32 = 256;
}

/// Reduce n / 10^scale for a scale up to 38. Only twos and fives can
/// cancel. Each remaining denominator divides 10^38 and fits u128.
pub(crate) const fn decimal_ratio(mut n: u128, scale: u32) -> (u128, u128) {
    debug_assert!(scale <= 38);
    let zeros = n.trailing_zeros();
    let twos = if zeros < scale { zeros } else { scale };
    n >>= twos;
    let mut fives = scale;
    while fives > 0 && n.is_multiple_of(5) {
        n /= 5;
        fives -= 1;
    }
    (n, 5u128.pow(fives) << (scale - twos))
}
