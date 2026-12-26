//! Two key policies for decimal floats.
//!
//! Finite checks the domain and compares numerical values. Total admits
//! special values and distinguishes representations using total_cmp.
//! Hashing must agree with each policy even for redundant DPD encodings.

use core::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    str::FromStr,
};

use crate::{
    ConversionError, DecimalArithmetic, DecimalConvert, DecimalFloat, DecimalInspect,
    DecimalInterchange, ParseError,
    operators::{accumulate, check, negate, one, operators, zero},
};

/// A finite decimal float with numerical equality, ordering and hashing.
///
/// Construction preserves the original quantum and sign of zero. Neither
/// affects key equality. Use [`Total`] to distinguish representations.
/// Arithmetic uses the underlying type's [`DecimalArithmetic`] rules, including
/// rounding. Each result is checked for finiteness.
///
/// ```
/// use numkit::{ConversionError, Finite, d64};
/// let price = "1.00".parse::<Finite<d64>>()?;
/// assert_eq!(price, Finite::new(d64::ONE)?);
/// assert_eq!(price.to_string(), "1.00");
/// assert_eq!(Finite::new(d64::NAN), Err(ConversionError::NonFinite));
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Debug, Clone, Copy)]
#[repr(transparent)]
pub struct Finite<T>(T);

impl<T: DecimalFloat> Finite<T> {
    /// Wrap a decimal without changing its representation.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::NonFinite`] for infinities and NaNs.
    pub fn new(value: T) -> Result<Self, ConversionError> {
        if value.is_finite() {
            Ok(Self(value))
        } else {
            Err(ConversionError::NonFinite)
        }
    }

    /// Recover the original decimal, including its quantum.
    pub fn into_inner(self) -> T {
        self.0
    }
}

impl<T: DecimalFloat + DecimalArithmetic> Finite<T> {
    /// Add two finite values.
    ///
    /// # Errors
    ///
    /// Rejects a nonfinite result.
    pub fn try_add(&self, rhs: &Self) -> Result<Self, ConversionError> {
        Self::new(self.0.try_add(&rhs.0)?)
    }

    /// Subtract two finite values.
    ///
    /// # Errors
    ///
    /// Rejects a nonfinite result.
    pub fn try_sub(&self, rhs: &Self) -> Result<Self, ConversionError> {
        Self::new(self.0.try_sub(&rhs.0)?)
    }

    /// Multiply two finite values.
    ///
    /// # Errors
    ///
    /// Rejects a nonfinite result.
    pub fn try_mul(&self, rhs: &Self) -> Result<Self, ConversionError> {
        Self::new(self.0.try_mul(&rhs.0)?)
    }

    /// Divide two finite values.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor or a nonfinite result.
    pub fn try_div(&self, rhs: &Self) -> Result<Self, ConversionError> {
        if rhs.0.is_zero() {
            return Err(ConversionError::DivisionByZero);
        }
        Self::new(self.0.try_div(&rhs.0)?)
    }

    /// Remainder after truncating division.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor or a nonfinite result.
    pub fn try_rem(&self, rhs: &Self) -> Result<Self, ConversionError> {
        if rhs.0.is_zero() {
            return Err(ConversionError::DivisionByZero);
        }
        Self::new(self.0.try_rem(&rhs.0)?)
    }

    /// Compute `self * b + c` with a single rounding.
    ///
    /// # Errors
    ///
    /// Rejects a nonfinite result.
    pub fn try_mul_add(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
        Self::new(self.0.try_mul_add(&b.0, &c.0)?)
    }
}

// A nonfinite result has no representation and panics.
operators! {
    [T: DecimalFloat + DecimalArithmetic] Finite<T>, [];
    + |a, b| check(a.try_add(b));
    - |a, b| check(a.try_sub(b));
    * |a, b| check(a.try_mul(b));
    / |a, b| check(a.try_div(b));
    % |a, b| check(a.try_rem(b));
}
negate!([T: DecimalFloat + DecimalArithmetic] Finite<T>, []; |a| Finite(check(a.0.try_neg())));
accumulate!(
    [T: DecimalFloat + DecimalArithmetic + DecimalConvert] Finite<T>, [];
    Self(zero()), Self(one())
);

impl<T: DecimalFloat> AsRef<T> for Finite<T> {
    fn as_ref(&self) -> &T {
        &self.0
    }
}

impl<T: DecimalFloat + FromStr<Err = ParseError>> FromStr for Finite<T> {
    type Err = ConversionError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s.parse().map_err(|_| ConversionError::Invalid)?)
    }
}

impl<T: DecimalFloat + fmt::Display> fmt::Display for Finite<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T: DecimalFloat> PartialEq for Finite<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl<T: DecimalFloat> Eq for Finite<T> {}

impl<T: DecimalFloat> PartialOrd for Finite<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: DecimalFloat> Ord for Finite<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        // Only NaNs are unordered, and construction excludes them.
        self.0.partial_cmp(&other.0).unwrap_or(Ordering::Equal)
    }
}

impl<T: DecimalFloat + DecimalInspect> Hash for Finite<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        if self.0.is_zero() {
            0u8.hash(state);
            return;
        }
        // The leading position is independent of the number of stored
        // trailing zeros, even at either extreme of the exponent range.
        let len = self.0.significant_digits();
        1u8.hash(state);
        self.0.is_sign_negative().hash(state);
        self.0.adjusted().hash(state);
        len.hash(state);
        for digit in self.0.digits().take(len) {
            digit.hash(state);
        }
    }
}

/// A decimal float ordered by [`total_cmp`](crate::DecimalClassify::total_cmp).
///
/// Sign, quantum, NaN kind and diagnostic digits participate in comparisons
/// and hashing. Redundant bits in an interchange encoding are ignored.
/// Use [`Finite`] for numerical keys that exclude NaNs and infinities.
///
/// ```
/// use numkit::{Total, d64};
/// assert!(Total::new(-d64::ZERO) < Total::new(d64::ZERO));
/// assert_eq!(Total::new(d64::NAN), Total::new(d64::NAN));
/// ```
#[derive(Debug, Clone, Copy)]
#[repr(transparent)]
pub struct Total<T>(T);

impl<T: DecimalFloat> Total<T> {
    /// Wrap any decimal float, including infinities and NaNs.
    pub const fn new(value: T) -> Self {
        Self(value)
    }

    /// Return the original decimal, preserving any redundant encoding.
    pub fn into_inner(self) -> T {
        self.0
    }
}

// Floating arithmetic returns infinities and NaNs instead of failing.
operators! {
    [T: DecimalFloat + DecimalArithmetic] Total<T>, [];
    + |a, b| Total(check(a.0.try_add(&b.0)));
    - |a, b| Total(check(a.0.try_sub(&b.0)));
    * |a, b| Total(check(a.0.try_mul(&b.0)));
    / |a, b| Total(check(a.0.try_div(&b.0)));
    % |a, b| Total(check(a.0.try_rem(&b.0)));
}
negate!([T: DecimalFloat + DecimalArithmetic] Total<T>, []; |a| Total(check(a.0.try_neg())));
accumulate!(
    [T: DecimalFloat + DecimalArithmetic + DecimalConvert] Total<T>, [];
    Self(zero()), Self(one())
);

impl<T: DecimalFloat> From<T> for Total<T> {
    fn from(value: T) -> Self {
        Self::new(value)
    }
}

impl<T: DecimalFloat> AsRef<T> for Total<T> {
    fn as_ref(&self) -> &T {
        &self.0
    }
}

impl<T: DecimalFloat + FromStr> FromStr for Total<T> {
    type Err = T::Err;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        s.parse().map(Self::new)
    }
}

impl<T: DecimalFloat + fmt::Display> fmt::Display for Total<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl<T: DecimalFloat> PartialEq for Total<T> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl<T: DecimalFloat> Eq for Total<T> {}

impl<T: DecimalFloat> PartialOrd for Total<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T: DecimalFloat> Ord for Total<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0)
    }
}

impl<T: DecimalInterchange> Hash for Total<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.canonical().to_be_bytes().as_ref().hash(state);
    }
}

#[cfg(feature = "alloc")]
impl Hash for Total<crate::Decimal> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.is_sign_negative().hash(state);
        self.0.is_infinite().hash(state);
        self.0.is_nan().hash(state);
        self.0.is_signaling().hash(state);
        self.0.exponent().hash(state);
        self.0.coefficient_limbs().as_slice().hash(state);
    }
}
