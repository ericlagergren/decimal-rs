//! Finite closed intervals. Every arithmetic result encloses the exact
//! range for independent operands. A repeated operand can introduce
//! dependency overestimation, so squaring has a dedicated operation.

use core::fmt;

use crate::{
    ConversionError, DecimalArithmetic, DecimalConvert, DecimalExpRound, DecimalInterchange,
    DecimalOperand, Rounding,
    Rounding::{Ceiling, Floor},
    Status,
};

/// A pair of ordered, finite endpoints. Both endpoints are included.
///
/// Use [`Interval::enclose`] when converting a value that might require
/// rounding. A singleton represents the supplied decimal exactly.
///
/// ```
/// use decimal::{Fixed64, Interval};
/// type Cents = Fixed64<2>;
/// let dollar = Interval::singleton(Cents::from_raw(100))?;
/// let three = Interval::singleton(Cents::from_raw(300))?;
/// let share = dollar.try_div(three)?;
/// assert_eq!(share.bounds(), (Cents::from_raw(33), Cents::from_raw(34)));
/// # Ok::<(), decimal::ConversionError>(())
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[must_use]
pub struct Interval<T> {
    /// Least element.
    lo: T,
    /// Greatest element.
    hi: T,
}

/// Types with directed arithmetic suitable for interval endpoints.
/// Implemented by the fixed-width numeric types, including runtime scales.
pub trait IntervalEndpoint: DecimalArithmetic + DecimalConvert + Copy + sealed::Directed {}
impl<T: DecimalArithmetic + DecimalConvert + Copy + sealed::Directed> IntervalEndpoint for T {}

/// Keep all outward rounding in the existing decimal kernels.
mod sealed {
    use crate::{
        Compact64, ConversionError, DecimalFixed, DecimalInterchange, DotNetDecimal, Fixed32,
        Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Rounding, Scaled96, Scaled128, Scaled256,
    };

    /// Endpoints are finite and all operations are fallible.
    pub trait Directed: Sized {
        /// An exactly representable zero.
        const ORIGIN: Self;
        /// Directed addition or subtraction.
        fn sum_bound(self, b: Self, sub: bool, r: Rounding) -> Result<Self, ConversionError>;
        /// Multiply, optionally fusing an addend.
        fn product_bound(
            self,
            b: Self,
            c: Option<Self>,
            r: Rounding,
        ) -> Result<Self, ConversionError>;
        /// Divide by a nonzero endpoint.
        fn quotient_bound(self, b: Self, r: Rounding) -> Result<Self, ConversionError>;
        /// Square root of a nonnegative endpoint.
        fn root_bound(self, r: Rounding) -> Result<Self, ConversionError>;
    }
    impl<T: DecimalInterchange> Directed for T {
        const ORIGIN: Self = T::ZERO;
        fn sum_bound(self, b: Self, sub: bool, r: Rounding) -> Result<Self, ConversionError> {
            super::finite(if sub {
                self.sub_round(b, r)
            } else {
                self.add_round(b, r)
            })
        }
        fn product_bound(
            self,
            b: Self,
            c: Option<Self>,
            r: Rounding,
        ) -> Result<Self, ConversionError> {
            super::finite(match c {
                Some(c) => self.mul_add_round(b, c, r),
                None => self.mul_round(b, r),
            })
        }
        fn quotient_bound(self, b: Self, r: Rounding) -> Result<Self, ConversionError> {
            super::finite(self.div_round(b, r))
        }
        fn root_bound(self, r: Rounding) -> Result<Self, ConversionError> {
            super::finite(self.sqrt_round(r))
        }
    }

    /// Runtime scales may discard digits even in addition. Align first,
    /// then choose the destination scale using the requested direction.
    macro_rules! fixed {
        (@term $x:ident, compact) => { $x.fields().wide() };
        (@term $x:ident, wide) => { $x.fields() };
        ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $width:ident) => {
            impl$(<$(const $s: i16),+>)? Directed for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
                const ORIGIN: Self = Self::ZERO;

                fn sum_bound(self, b: Self, sub: bool, r: Rounding) -> Result<Self, ConversionError> {
                    let mut y = fixed!(@term b, $width);
                    y.neg ^= sub;
                    let value = fixed!(@term self, $width).sum(y, r == Rounding::Floor);
                    Self::fit(value, Some(r))
                }

                fn product_bound(
                    self,
                    b: Self,
                    c: Option<Self>,
                    r: Rounding,
                ) -> Result<Self, ConversionError> {
                    match c {
                        Some(c) => self.try_mul_add_round(&b, &c, r),
                        None => self.try_mul_round(&b, r),
                    }
                }

                fn quotient_bound(self, b: Self, r: Rounding) -> Result<Self, ConversionError> {
                    self.try_div_round(&b, r)
                }

                fn root_bound(self, r: Rounding) -> Result<Self, ConversionError> {
                    self.try_sqrt_round(r)
                }
            }
        };
    }
    fixed!(Fixed32<S>, compact);
    fixed!(Fixed64<S>, compact);
    fixed!(Fixed96<S>, compact);
    fixed!(Fixed128<S>, compact);
    fixed!(Fixed256<S>, wide);
    fixed!(Numeric<P,S> where P, wide);
    fixed!(Compact64, compact);
    fixed!(DotNetDecimal, compact);
    fixed!(Scaled96, compact);
    fixed!(Scaled128, compact);
    fixed!(Scaled256, wide);
}

/// Preserve directed underflow. A saturated endpoint on overflow or
/// an undecided elementary result cannot certify a finite interval.
fn finite<T: DecimalInterchange>((x, f): (T, Status)) -> Result<T, ConversionError> {
    if f.contains(Status::OVERFLOW) || f.contains(Status::INSUFFICIENT_STORAGE) {
        return Err(ConversionError::Range);
    }
    if !x.is_finite() {
        return Err(ConversionError::NonFinite);
    }
    Ok(x)
}

/// Smaller of two comparable finite values.
fn min<T: PartialOrd>(a: T, b: T) -> T {
    if b < a { b } else { a }
}

/// Larger of two comparable finite values.
fn max<T: PartialOrd>(a: T, b: T) -> T {
    if b > a { b } else { a }
}

impl<T: IntervalEndpoint> Interval<T> {
    /// Construct a closed interval, retaining the supplied endpoint quanta.
    ///
    /// # Errors
    ///
    /// Rejects unordered bounds, NaNs and infinities.
    pub fn new(lower: T, upper: T) -> Result<Self, ConversionError> {
        if !lower.is_finite() || !upper.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if lower > upper {
            return Err(ConversionError::Invalid);
        }
        Ok(Self {
            lo: lower,
            hi: upper,
        })
    }

    /// A point interval.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values.
    pub fn singleton(x: T) -> Result<Self, ConversionError> {
        Self::new(x, x)
    }

    /// Convert an operand with downward and upward rounding.
    ///
    /// # Errors
    ///
    /// Both endpoints must fit and be finite.
    pub fn enclose(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
        Self::new(
            T::try_from_rounded(x, Floor)?,
            T::try_from_rounded(x, Ceiling)?,
        )
    }

    /// Return both endpoints in increasing order.
    pub const fn bounds(self) -> (T, T) {
        (self.lo, self.hi)
    }

    /// Lower endpoint.
    pub const fn lower(self) -> T {
        self.lo
    }

    /// Upper endpoint.
    pub const fn upper(self) -> T {
        self.hi
    }

    /// Whether both endpoints have the same numeric value.
    pub fn is_singleton(self) -> bool {
        self.lo == self.hi
    }

    /// Membership includes both boundaries.
    pub fn contains(self, x: T) -> bool {
        self.lo <= x && x <= self.hi
    }

    /// Both signs of zero count as zero.
    pub fn contains_zero(self) -> bool {
        self.contains(T::ORIGIN)
    }

    /// Whether the entire other interval is contained.
    pub fn encloses(self, b: Self) -> bool {
        self.lo <= b.lo && b.hi <= self.hi
    }

    /// Smallest closed interval containing both inputs.
    pub fn hull(self, b: Self) -> Self {
        Self {
            lo: min(self.lo, b.lo),
            hi: max(self.hi, b.hi),
        }
    }

    /// Common values, or `None` for disjoint inputs.
    pub fn intersection(self, b: Self) -> Option<Self> {
        let lo = max(self.lo, b.lo);
        let hi = min(self.hi, b.hi);
        (lo <= hi).then_some(Self { lo, hi })
    }

    /// Upper bound on the distance between the endpoints.
    ///
    /// # Errors
    ///
    /// The width can exceed the finite range even when both endpoints fit.
    pub fn try_width(self) -> Result<T, ConversionError> {
        self.hi.sum_bound(self.lo, true, Ceiling)
    }

    /// Reflect about zero.
    ///
    /// # Errors
    ///
    /// Rejects an unrepresentable negation.
    pub fn try_neg(self) -> Result<Self, ConversionError> {
        Self::new(self.hi.try_neg()?, self.lo.try_neg()?)
    }

    /// Range of the absolute value.
    ///
    /// # Errors
    ///
    /// Rejects an unrepresentable magnitude.
    pub fn try_abs(self) -> Result<Self, ConversionError> {
        let (a, b) = (self.lo.try_abs()?, self.hi.try_abs()?);
        Self::new(
            if self.contains_zero() {
                T::ORIGIN
            } else {
                min(a, b)
            },
            max(a, b),
        )
    }

    /// Enclose the sum.
    ///
    /// # Errors
    ///
    /// Both outward bounds must fit.
    pub fn try_add(self, b: Self) -> Result<Self, ConversionError> {
        Self::new(
            self.lo.sum_bound(b.lo, false, Floor)?,
            self.hi.sum_bound(b.hi, false, Ceiling)?,
        )
    }

    /// Enclose the difference, reversing the subtrahend bounds.
    ///
    /// # Errors
    ///
    /// Both outward bounds must fit.
    pub fn try_sub(self, b: Self) -> Result<Self, ConversionError> {
        Self::new(
            self.lo.sum_bound(b.hi, true, Floor)?,
            self.hi.sum_bound(b.lo, true, Ceiling)?,
        )
    }

    /// Take extrema across a rectangle. Products, fused products with
    /// fixed addend and quotients away from zero are monotone in each
    /// variable separately when the other variable is held fixed.
    fn corners(
        self,
        b: Self,
        op: impl Fn(T, T, Rounding) -> Result<T, ConversionError>,
    ) -> Result<Self, ConversionError> {
        let mut lo = op(self.lo, b.lo, Floor)?;
        let mut hi = op(self.lo, b.lo, Ceiling)?;
        for (x, y) in [(self.lo, b.hi), (self.hi, b.lo), (self.hi, b.hi)] {
            lo = min(lo, op(x, y, Floor)?);
            hi = max(hi, op(x, y, Ceiling)?);
        }
        Self::new(lo, hi)
    }

    /// Enclose products of two independent values.
    ///
    /// # Errors
    ///
    /// Both outward bounds must fit.
    pub fn try_mul(self, b: Self) -> Result<Self, ConversionError> {
        self.corners(b, |x, y, r| x.product_bound(y, None, r))
    }

    /// Enclose `self * b + c` without rounding the intermediate product.
    ///
    /// # Errors
    ///
    /// Both final bounds must fit.
    pub fn try_mul_add(self, b: Self, c: Self) -> Result<Self, ConversionError> {
        self.corners(b, |x, y, r| {
            x.product_bound(y, Some(if r == Floor { c.lo } else { c.hi }), r)
        })
    }

    /// Enclose the quotient over a strictly positive or negative divisor.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::DivisionByZero`] if the divisor contains
    /// zero, including at a boundary. Both outward bounds must fit.
    pub fn try_div(self, b: Self) -> Result<Self, ConversionError> {
        if b.contains_zero() {
            return Err(ConversionError::DivisionByZero);
        }
        self.corners(b, T::quotient_bound)
    }

    /// Enclose the square of one variable, respecting its dependence on itself.
    ///
    /// # Errors
    ///
    /// Both outward bounds must fit.
    pub fn try_square(self) -> Result<Self, ConversionError> {
        let (a, b) = if self.lo.total_cmp_abs(&self.hi).is_gt() {
            (self.hi, self.lo)
        } else {
            (self.lo, self.hi)
        };
        Self::new(
            if self.contains_zero() {
                T::ORIGIN
            } else {
                a.product_bound(a, None, Floor)?
            },
            b.product_bound(b, None, Ceiling)?,
        )
    }

    /// Enclose square roots of all values.
    ///
    /// # Errors
    ///
    /// Rejects any negative part of the domain or an unrepresentable bound.
    pub fn try_sqrt(self) -> Result<Self, ConversionError> {
        if self.lo < T::ORIGIN {
            return Err(ConversionError::Invalid);
        }
        Self::new(self.lo.root_bound(Floor)?, self.hi.root_bound(Ceiling)?)
    }
}

impl<T: IntervalEndpoint + DecimalExpRound> Interval<T> {
    /// Enclose the natural exponential using directed endpoint evaluations.
    ///
    /// # Errors
    ///
    /// Rejects overflow and undecidable rounding.
    pub fn try_exp(self) -> Result<Self, ConversionError> {
        Self::new(
            finite(self.lo.exp_round(Floor))?,
            finite(self.hi.exp_round(Ceiling))?,
        )
    }

    /// Enclose the natural logarithm on a strictly positive interval.
    ///
    /// # Errors
    ///
    /// Rejects nonpositive inputs and undecidable rounding.
    pub fn try_ln(self) -> Result<Self, ConversionError> {
        if self.lo <= T::ZERO {
            return Err(ConversionError::Invalid);
        }
        Self::new(
            finite(self.lo.ln_round(Floor))?,
            finite(self.hi.ln_round(Ceiling))?,
        )
    }
}
impl<T: fmt::Display> fmt::Display for Interval<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}, {}]", self.lo, self.hi)
    }
}
