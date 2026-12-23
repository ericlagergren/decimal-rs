//! Variable-scale arithmetic for the four-word decimal layout.

use core::{cmp::Ordering, fmt, ops, str::FromStr};

use super::{rescale, rounded};
use crate::{Context, ConversionError, Decimal, Rounding, Small};

/// A decimal with the four-word layout of `System.Decimal.GetBits`.
///
/// The first three words hold an unsigned 96-bit coefficient,
/// least significant word first. In the last word, bits 16 to
/// 23 hold the scale and bit 31 holds the sign. All other
/// bits must be zero. The scale ranges from 0 through 28.
///
/// Parsing and `TryFrom` require an exact value. Arithmetic
/// rounds to nearest with ties to even when necessary.
///
/// # Examples
///
/// ```
/// use decimal::DotNetDecimal;
///
/// let x = DotNetDecimal::new(true, 1230, 2)?;
/// assert_eq!(x.to_bits(), [1230, 0, 0, 0x8002_0000]);
/// assert_eq!(x.to_string(), "-12.30");
/// # Ok::<(), decimal::ConversionError>(())
/// ```
#[derive(Copy, Clone, Debug, Default)]
#[repr(transparent)]
pub struct DotNetDecimal([u32; 4]);

impl DotNetDecimal {
    /// Maximum magnitude of the unscaled integer.
    pub const MAX_COEFFICIENT: u128 = (1 << 96) - 1;

    /// Constructs a decimal, preserving a possible negative zero.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the coefficient exceeds 96 bits
    /// or the scale exceeds 28.
    pub const fn new(
        negative: bool,
        coefficient: u128,
        scale: u8,
    ) -> Result<Self, ConversionError> {
        if coefficient > Self::MAX_COEFFICIENT || scale > 28 {
            return Err(ConversionError::Range);
        }
        Ok(Self([
            coefficient as u32,
            (coefficient >> 32) as u32,
            (coefficient >> 64) as u32,
            (negative as u32) << 31 | (scale as u32) << 16,
        ]))
    }

    /// Constructs a decimal from its four raw words.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Invalid`] if a reserved bit
    /// is set or the scale exceeds 28.
    pub const fn from_bits(words: [u32; 4]) -> Result<Self, ConversionError> {
        if words[3] & 0x7f00_ffff != 0 || (words[3] >> 16) & 255 > 28 {
            return Err(ConversionError::Invalid);
        }
        Ok(Self(words))
    }

    /// Returns the low, middle, high and flags words.
    pub const fn to_bits(self) -> [u32; 4] {
        self.0
    }

    /// Unsigned 96-bit coefficient.
    pub const fn coefficient(self) -> u128 {
        self.0[0] as u128 | (self.0[1] as u128) << 32 | (self.0[2] as u128) << 64
    }

    /// Decimal places.
    pub const fn scale(self) -> u8 {
        (self.0[3] >> 16) as u8
    }

    /// Raw sign bit.
    pub const fn is_sign_negative(self) -> bool {
        self.0[3] >> 31 != 0
    }

    /// Find the finest fitting scale. Without a rounding mode require exact
    /// conversion.
    fn fit(x: &Decimal, r: Option<Rounding>) -> Result<Self, ConversionError> {
        if !x.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        // Try the finest scale first. Each attempt starts
        // with the original value. Rounding a previous attempt
        // could turn an inexact result into a false midpoint.
        let start = x.scale().clamp(0, 28) as u8;
        for s in (0..=start).rev() {
            match rescale(x, s, r) {
                Ok(m) if m <= Self::MAX_COEFFICIENT => return Self::new(x.neg, m, s),
                Err(ConversionError::Inexact) => return Err(ConversionError::Inexact),
                _ => {}
            }
        }
        Err(ConversionError::Range)
    }

    /// Converts with a single rounding at the finest scale that fits.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::NonFinite`] for special values or
    /// [`ConversionError::Range`] if no scale fits.
    pub fn round_from(x: &Decimal, r: Rounding) -> Result<Self, ConversionError> {
        Self::fit(x, Some(r))
    }

    /// Align the two scales before performing signed addition or subtraction.
    fn add_sub(self, b: Self, sub: bool) -> Result<Self, ConversionError> {
        let s = self.scale().max(b.scale());
        let scaled = |x: Self| -> Option<i128> {
            let v = x.coefficient() as i128;
            (if x.is_sign_negative() { -v } else { v })
                .checked_mul(10i128.pow(u32::from(s - x.scale())))
        };
        if let (Some(a), Some(b)) = (scaled(self), scaled(b))
            && let Some(z) = a.checked_add(if sub { -b } else { b })
            && z.unsigned_abs() <= Self::MAX_COEFFICIENT
        {
            return Self::new(z < 0, z.unsigned_abs(), s);
        }
        let mut c = Context::UNLIMITED;
        let z = if sub {
            c.sub(&self, &b)
        } else {
            c.add(&self, &b)
        };
        Self::round_from(&z, Rounding::HalfEven)
    }

    /// Checked addition.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the rounded sum exceeds the
    /// coefficient range.
    pub fn checked_add(self, b: Self) -> Result<Self, ConversionError> {
        self.add_sub(b, false)
    }

    /// Checked subtraction.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the rounded difference exceeds
    /// the coefficient range.
    pub fn checked_sub(self, b: Self) -> Result<Self, ConversionError> {
        self.add_sub(b, true)
    }

    /// Checked multiplication.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the rounded product exceeds the
    /// coefficient range.
    pub fn checked_mul(self, b: Self) -> Result<Self, ConversionError> {
        let m = Small(self.coefficient()).mul(&Small(b.coefficient()));
        let neg = self.is_sign_negative() ^ b.is_sign_negative();
        let s = self.scale() + b.scale();
        if let Small(n) = m
            && n <= Self::MAX_COEFFICIENT
            && s <= 28
        {
            return Self::new(neg, n, s);
        }
        Self::round_from(&Decimal::raw(neg, m, -i64::from(s)), Rounding::HalfEven)
    }

    /// Checked division. Trailing zeros stop at the preferred scale.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor with [`ConversionError::DivisionByZero`] and an
    /// oversized quotient with [`ConversionError::Range`].
    pub fn checked_div(self, b: Self) -> Result<Self, ConversionError> {
        if b.coefficient() == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        let neg = self.is_sign_negative() ^ b.is_sign_negative();
        let preferred = self.scale().saturating_sub(b.scale());
        let a = Small(self.coefficient());
        let d = Small(b.coefficient());
        if let Some((Small(q), places)) = a.terminating(b.coefficient()) {
            let scale = i32::from(self.scale()) - i32::from(b.scale()) + places as i32;
            if (0..=28).contains(&scale) && q <= Self::MAX_COEFFICIENT {
                return Self::new(neg, q, scale as u8);
            }
        }

        // An order estimate is at most one digit high. A 96-bit integer
        // has at most 29 decimal digits, so at most three scales need testing.
        let order =
            a.digits() as i32 - d.digits() as i32 + i32::from(b.scale()) - i32::from(self.scale());
        let start = (29 - order).clamp(0, 28) as u8;
        for s in (0..=start).rev() {
            let k = i32::from(s) + i32::from(b.scale()) - i32::from(self.scale());
            let q = rounded(
                a.scale(k.max(0) as usize),
                d.scale((-k).max(0) as usize),
                neg,
                Rounding::HalfEven,
            );
            if let Ok(mut m) = q
                && m <= Self::MAX_COEFFICIENT
            {
                let mut scale = s;
                while scale > preferred && m % 10 == 0 {
                    m /= 10;
                    scale -= 1;
                }
                return Self::new(neg, m, scale);
            }
        }
        Err(ConversionError::Range)
    }

    /// Exact remainder.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::DivisionByZero`] for a zero divisor.
    pub fn checked_rem(self, b: Self) -> Result<Self, ConversionError> {
        if b.coefficient() == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        let mut c = Context::UNLIMITED;
        Self::try_from(&c.rem(&self, &b))
    }
}

impl From<DotNetDecimal> for Decimal {
    fn from(x: DotNetDecimal) -> Self {
        Self::raw(
            x.is_sign_negative(),
            Small(x.coefficient()),
            -i64::from(x.scale()),
        )
    }
}

impl TryFrom<&Decimal> for DotNetDecimal {
    type Error = ConversionError;

    fn try_from(x: &Decimal) -> Result<Self, ConversionError> {
        Self::fit(x, None)
    }
}

impl FromStr for DotNetDecimal {
    type Err = ConversionError;

    fn from_str(s: &str) -> Result<Self, ConversionError> {
        Self::try_from(&s.parse::<Decimal>().map_err(|_| ConversionError::Invalid)?)
    }
}

impl fmt::Display for DotNetDecimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        Decimal::from(*self).format_fixed(f)
    }
}

impl PartialEq for DotNetDecimal {
    fn eq(&self, b: &Self) -> bool {
        self.cmp(b).is_eq()
    }
}

impl Eq for DotNetDecimal {}

impl PartialOrd for DotNetDecimal {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}

impl Ord for DotNetDecimal {
    fn cmp(&self, b: &Self) -> Ordering {
        Decimal::from(*self)
            .partial_cmp(&Decimal::from(*b))
            .unwrap_or(Ordering::Equal)
    }
}

impl ops::Neg for DotNetDecimal {
    type Output = Self;

    fn neg(mut self) -> Self {
        self.0[3] ^= 1 << 31;
        self
    }
}

impl ops::Neg for &DotNetDecimal {
    type Output = DotNetDecimal;

    fn neg(self) -> DotNetDecimal {
        -*self
    }
}
