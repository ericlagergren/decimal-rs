//! Validated public access to the shared unsigned coefficient engine.
use alloc::vec::Vec;

use super::{BASE, Coeff, Small};
use crate::{
    BigUint, ConversionError, Decimal, MAX_EXPONENT, MAX_PRECISION,
    operators::{accumulate, check, operators},
};

/// Unsigned, arbitrary-precision integer in radix 10¹⁹.
///
/// Values through `u128::MAX` are inline. Larger values own a canonical
/// little-endian word vector. Arithmetic is exact and has no context.
/// This type shares its representation and algorithms with [`Decimal`].
///
/// ```
/// use numkit::{DecimalUint, Decimal};
/// let n = DecimalUint::from_limbs_le(vec![1, 1])?;
/// let (q,r) = n.div_rem(&DecimalUint::new(10)).unwrap();
/// assert_eq!(r, DecimalUint::new(1));
/// assert_eq!(q, DecimalUint::new(1_000_000_000_000_000_000));
/// let d = Decimal::from_coefficient(false, n, -2)?;
/// assert_eq!(d.coefficient_limbs().as_slice(), &[1, 1]);
/// # Ok::<(), numkit::ConversionError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct DecimalUint(Coeff);

/// Little-endian coefficient words. Large values borrow the stored slice,
/// small values carry their digits inline. Zero has one word.
#[derive(Debug, Clone, Copy)]
pub struct CoefficientLimbs<'a>(View<'a>);

/// Only the canonical constructor can choose the inline length.
#[derive(Debug, Clone, Copy)]
enum View<'a> {
    /// Inline words and significant length.
    Inline([u64; 3], usize),
    /// Borrowed promoted coefficient.
    Borrowed(&'a [u64]),
}

impl<'a> CoefficientLimbs<'a> {
    /// Pack an inline value or borrow the entire promoted slice.
    const fn view(x: &'a Coeff) -> Self {
        match x {
            Coeff::Large(w) => Self(View::Borrowed(w.as_slice())),
            Small(_) => {
                let mut buf = [0; 3];
                let n = x.words(&mut buf).len();
                Self(View::Inline(buf, n))
            }
        }
    }
    /// Access words from least to most significant without allocating.
    pub const fn as_slice(&self) -> &[u64] {
        match &self.0 {
            View::Inline(w, n) => w.split_at(*n).0,
            View::Borrowed(w) => w,
        }
    }
}

impl DecimalUint {
    /// Exclusive upper bound on a limb.
    pub const RADIX: u64 = BASE;
    /// Construct a small value without allocating.
    pub const fn new(value: u128) -> Self {
        Self(Small(value))
    }
    /// Construct from owned little-endian words. Leading zeros are ignored.
    /// The empty vector denotes zero.
    ///
    /// # Errors
    /// Rejects any word greater than or equal to the radix.
    pub fn from_limbs_le(words: Vec<u64>) -> Result<Self, ConversionError> {
        if words.iter().any(|&w| w >= BASE) {
            return Err(ConversionError::Invalid);
        }
        Ok(Self(Coeff::pack(words)))
    }
    /// View the magnitude without copying a large coefficient.
    pub const fn limbs(&self) -> CoefficientLimbs<'_> {
        CoefficientLimbs::view(&self.0)
    }
    /// Move the coefficient out, allocating only for an inline value.
    pub fn into_limbs_le(self) -> Vec<u64> {
        match self.0 {
            Coeff::Large(v) => v,
            x => x.words(&mut [0; 3]).to_vec(),
        }
    }
    /// Decimal length, counting zero as one digit.
    pub const fn digits(&self) -> usize {
        self.0.digits()
    }
    /// Exact sum.
    pub fn add(&self, b: &Self) -> Self {
        Self(self.0.add(&b.0))
    }
    /// Exact difference, or None on unsigned underflow.
    pub fn checked_sub(&self, b: &Self) -> Option<Self> {
        (self >= b).then(|| Self(self.0.sub(&b.0)))
    }
    /// Exact product.
    pub fn mul(&self, b: &Self) -> Self {
        Self(self.0.mul(&b.0))
    }
    /// Euclidean quotient and remainder, or None for a zero divisor.
    pub fn div_rem(&self, b: &Self) -> Option<(Self, Self)> {
        if b.0 == Small(0) {
            return None;
        }
        let (q, r) = self.0.div_rem(&b.0);
        Some((Self(q), Self(r)))
    }
    /// Floor square root and the remainder after subtracting its square.
    pub fn sqrt_rem(&self) -> (Self, Self) {
        let (s, r) = self.0.sqrt_rem();
        (Self(s), Self(r))
    }
}

// Unsigned underflow and zero divisors panic.
operators! {
    [] DecimalUint, [];
    + |a, b| DecimalUint::add(a, b);
    - |a, b| check(a.checked_sub(b).ok_or(ConversionError::Range));
    * |a, b| DecimalUint::mul(a, b);
    / |a, b| check(a.div_rem(b).ok_or(ConversionError::DivisionByZero)).0;
    % |a, b| check(a.div_rem(b).ok_or(ConversionError::DivisionByZero)).1;
}
accumulate!([] DecimalUint, []; Self::new(0), Self::new(1));

impl From<BigUint> for DecimalUint {
    fn from(n: BigUint) -> Self {
        Self(n.into())
    }
}
impl From<DecimalUint> for BigUint {
    fn from(n: DecimalUint) -> Self {
        n.0.big()
    }
}

impl Decimal {
    /// Build a finite decimal, taking ownership of the coefficient.
    ///
    /// # Errors
    /// Returns [`ConversionError::Range`] for an out-of-range exponent.
    pub fn from_coefficient(
        negative: bool,
        coefficient: DecimalUint,
        exponent: i64,
    ) -> Result<Self, ConversionError> {
        Self::check_exponent(exponent)?;
        Ok(Self::raw(negative, coefficient.0, exponent))
    }
    /// Check a finite construction exponent before any conversion.
    pub(crate) const fn check_exponent(exponent: i64) -> Result<(), ConversionError> {
        if exponent.unsigned_abs() > (MAX_EXPONENT + MAX_PRECISION as i64) as u64 {
            return Err(ConversionError::Range);
        }
        Ok(())
    }
    /// Construct a finite decimal from borrowed base-10¹⁹ words, low word first.
    ///
    /// # Errors
    /// Rejects invalid limbs or an out-of-range exponent.
    pub fn from_decimal_limbs(
        negative: bool,
        words: &[u64],
        exponent: i64,
    ) -> Result<Self, ConversionError> {
        Self::check_exponent(exponent)?;
        let coefficient = DecimalUint::from_limbs_le(words.to_vec())?;
        Ok(Self::raw(negative, coefficient.0, exponent))
    }
    /// View the coefficient, NaN payload, or zero for infinity without allocation.
    pub const fn coefficient_limbs(&self) -> CoefficientLimbs<'_> {
        CoefficientLimbs::view(&self.coeff)
    }
    /// Move the coefficient or diagnostic payload out without converting.
    pub fn into_coefficient(self) -> DecimalUint {
        DecimalUint(self.coeff)
    }
}
