//! Exact text conversion between finite or recurring decimals and rational values.

use alloc::string::{String, ToString};

use num_bigint::Sign;
use num_integer::Integer;
use num_traits::ToPrimitive;

use crate::{
    BigInt, BigUint,
    ConversionError::{self, Invalid, Range},
    MAX_PRECISION, Rational,
};

/// Split a decimal suffix into the nonrepeating and repeating digits.
fn suffix(s: &str) -> Result<(&str, &str), ConversionError> {
    let Some((prefix, rest)) = s.split_once('(') else {
        return Ok((s, ""));
    };
    let cycle = rest.strip_suffix(')').ok_or(Invalid)?;
    if cycle.is_empty() {
        return Err(Invalid);
    }
    Ok((prefix, cycle))
}

/// Parse the signed exponent and count its digits, including leading zeros.
fn exponent(s: &str) -> Result<(i32, usize), ConversionError> {
    let digits = s.strip_prefix(['+', '-']).unwrap_or(s);
    if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return Err(Invalid);
    }
    Ok((s.parse().map_err(|_| Range)?, digits.len()))
}

/// A nonnegative remainder strictly below a positive denominator.
struct Fraction {
    /// Current residue of the absolute numerator after decimal shifts.
    remainder: BigUint,
    /// Unchanged throughout long division.
    denominator: BigUint,
}

impl Iterator for Fraction {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.remainder == BigUint::ZERO {
            return None;
        }
        self.remainder *= 10u8;
        let (digit, rest) = self.remainder.div_rem(&self.denominator);
        self.remainder = rest;
        // The dividend is below ten times the denominator.
        digit.to_u8()
    }
}

impl Rational {
    /// Read an exact decimal, optionally with recurring digits in parentheses
    /// and a signed base-ten exponent. A cycle requires a decimal point.
    /// The input must contain at least one digit before the exponent.
    /// Ordinary `FromStr` continues to accept integers and ratios.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Invalid`] for malformed text and
    /// [`ConversionError::Range`] for inputs beyond [`MAX_PRECISION`] as
    /// counted by [`Self::parse_decimal_with_limit`].
    ///
    /// ```
    /// use decimal::Rational;
    /// assert_eq!(Rational::parse_decimal("1.25e-3")?, Rational::new(1, 800)?);
    /// assert_eq!(Rational::parse_decimal("-0.1(6)")?, Rational::new(-1, 6)?);
    /// assert_eq!(Rational::parse_decimal("0.(9)")?, Rational::ONE);
    /// # Ok::<(), decimal::ConversionError>(())
    /// ```
    pub fn parse_decimal(s: &str) -> Result<Self, ConversionError> {
        Self::parse_decimal_with_limit(s, MAX_PRECISION)
    }

    /// Parse a decimal with a caller-supplied expansion budget. The total
    /// count of input digits and the mantissa digit count plus the absolute
    /// exponent must each fit `max_digits`, capped at [`MAX_PRECISION`].
    /// Leading zeros and the digits of a period count towards the limit.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Invalid`] for malformed text or
    /// [`ConversionError::Range`] when a limit is exceeded. The length
    /// check can reject an oversized string before syntax validation.
    pub fn parse_decimal_with_limit(s: &str, max_digits: usize) -> Result<Self, ConversionError> {
        let limit = max_digits.min(MAX_PRECISION);
        // At most two signs, a point, two parentheses and an exponent marker.
        if s.len() > limit + 6 {
            return Err(Range);
        }
        let neg = s.starts_with('-');
        let s = s.strip_prefix(['+', '-']).unwrap_or(s);
        let (m, (exp, exp_len)) = match s.split_once(['e', 'E']) {
            Some((m, e)) => (m, exponent(e)?),
            None => (s, (0, 0)),
        };
        let (whole, (frac, period)) = match m.split_once('.') {
            Some((a, b)) => (a, suffix(b)?),
            None => (m, ("", "")),
        };
        let digits = whole.len() + frac.len() + period.len();
        if digits == 0
            || ![whole, frac, period]
                .iter()
                .all(|part| part.bytes().all(|c| c.is_ascii_digit()))
        {
            return Err(Invalid);
        }
        if digits > limit || exp_len.max(exp.unsigned_abs() as usize) > limit - digits {
            return Err(Range);
        }

        // With prefix digits AB and repeating block C, form
        // (AB * (10^len(C) - 1) + C) / (10^len(C) - 1), then place the point.
        let mut n = if whole.is_empty() && frac.is_empty() {
            BigUint::ZERO
        } else {
            BigUint::parse_bytes([whole, frac].concat().as_bytes(), 10).ok_or(Invalid)?
        };
        let ten = BigUint::from(10u8);
        let mut d = BigUint::from(1u8);
        if !period.is_empty() {
            let cycle = BigUint::parse_bytes(period.as_bytes(), 10).ok_or(Invalid)?;
            if cycle != BigUint::ZERO {
                d = ten.pow(period.len() as u32) - 1u8;
                n = n * &d + cycle;
            }
        }
        if n == BigUint::ZERO {
            return Ok(Self::ZERO);
        }
        let shift = exp - frac.len() as i32;
        if shift > 0 {
            n *= ten.pow(shift as u32);
        } else if shift < 0 {
            d *= ten.pow(shift.unsigned_abs());
        }
        let sign = if neg { Sign::Minus } else { Sign::Plus };
        Self::from_ratio(BigInt::from_biguint(sign, n), d)
    }

    /// Stream fractional digits of the absolute value as integers from 0
    /// through 9. Integers have an empty expansion. A terminating expansion
    /// ends at its last nonzero digit and a recurring expansion never ends.
    ///
    /// ```
    /// use decimal::Rational;
    /// let x = Rational::new(-7, 6)?;
    /// assert!(x.decimal_digits().take(4).eq([1, 6, 6, 6]));
    /// # Ok::<(), decimal::ConversionError>(())
    /// ```
    pub fn decimal_digits(&self) -> impl Iterator<Item = u8> + use<> {
        let denominator = self.denominator();
        let remainder = self.numerator().magnitude() % &denominator;
        Fraction {
            remainder,
            denominator,
        }
    }

    /// Format a decimal exactly, writing one minimal period in parentheses.
    /// The budget counts all digits including the integer part and is capped
    /// at [`MAX_PRECISION`]. No remainder table or period-length guess is needed.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the complete expansion through
    /// one period cannot fit the digit budget.
    ///
    /// ```
    /// use decimal::Rational;
    /// let x = Rational::new(22, 7)?;
    /// assert_eq!(x.to_repeating_decimal(7)?, "3.(142857)");
    /// assert!(x.to_repeating_decimal(6).is_err());
    /// # Ok::<(), decimal::ConversionError>(())
    /// ```
    pub fn to_repeating_decimal(&self, max_digits: usize) -> Result<String, ConversionError> {
        let limit = max_digits.min(MAX_PRECISION);
        if limit == 0 {
            return Err(Range);
        }
        let n = self.numerator();
        let d = self.denominator();
        // 3322/1000 exceeds log2(10). Reject obviously oversized integers
        // before division or formatting, then check the exact digit count.
        let max_bits = (limit as u64 * 3322).div_ceil(1000);
        if n.bits().saturating_sub(d.bits()) > max_bits {
            return Err(Range);
        }
        let (whole, remainder) = n.magnitude().div_rem(&d);
        let mut out = whole.to_string();
        let remaining = limit.checked_sub(out.len()).ok_or(Range)?;
        if n.sign() == Sign::Minus {
            out.insert(0, '-');
        }
        if remainder == BigUint::ZERO {
            return Ok(out);
        }
        let (prefix, finite) = self.decimal_places();
        if prefix + u64::from(!finite) > remaining as u64 {
            return Err(Range);
        }
        out.push('.');
        let mut digits = Fraction {
            remainder,
            denominator: d,
        };
        for _ in 0..prefix {
            out.push(char::from(b'0' + digits.next().ok_or(Invalid)?));
        }
        if finite {
            return Ok(out);
        }
        // The denominator of the remaining fraction is now coprime to
        // ten. Its first returning remainder closes the minimal cycle.
        let start = digits.remainder.clone();
        out.push('(');
        for _ in prefix..remaining as u64 {
            out.push(char::from(b'0' + digits.next().ok_or(Invalid)?));
            if digits.remainder == start {
                out.push(')');
                return Ok(out);
            }
        }
        Err(Range)
    }
}
