//! Integer or signed numerator and unsigned denominator, in decimal.
use core::{fmt, str::FromStr};

use super::{Parts, Rational32, Rational64, Rational128, Rational256, Wide};
use crate::ConversionError;

/// Validate digits consistently across primitive and arbitrary precision parsers.
fn split(s: &str) -> Result<(bool, &str, &str), ConversionError> {
    let (n, d) = s.split_once('/').unwrap_or((s, "1"));
    let a = n.strip_prefix(['+', '-']).unwrap_or(n);
    if a.is_empty() || d.is_empty() || !a.bytes().chain(d.bytes()).all(|c| c.is_ascii_digit()) {
        return Err(ConversionError::Invalid);
    }
    Ok((n.starts_with('-'), a, d))
}

/// Parse up to 512 bits before reduction and destination checks.
fn read(s: &str) -> Result<Parts, ConversionError> {
    let (neg, a, b) = split(s)?;
    let n = Wide::from_str_radix(a, 10).map_err(|_| ConversionError::Range)?;
    let d = Wide::from_str_radix(b, 10).map_err(|_| ConversionError::Range)?;
    if d.bit_len() == 0 {
        return Err(ConversionError::DivisionByZero);
    }
    Ok(Parts { neg, n, d }.reduced())
}

/// Format directly from unsigned magnitudes, including the negative endpoint.
macro_rules! text {
    ($name:ident) => {
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                let p = self.parts();
                if p.neg {
                    f.write_str("-")?;
                }
                write!(f, "{}", p.n)?;
                if !self.is_integer() {
                    write!(f, "/{}", p.d)?;
                }
                Ok(())
            }
        }
        impl FromStr for $name {
            type Err = ConversionError;
            fn from_str(s: &str) -> Result<Self, Self::Err> {
                Self::fit(read(s)?)
            }
        }
    };
}
text!(Rational32);
text!(Rational64);
text!(Rational128);
text!(Rational256);

#[cfg(feature = "alloc")]
impl fmt::Display for super::Rational {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.numerator())?;
        if !self.is_integer() {
            write!(f, "/{}", self.denominator())?;
        }
        Ok(())
    }
}

/// Read decimal digits of any length. The parser of `BigUint` takes
/// quadratic time, but grouping digits and joining the groups in halves
/// follows the cost of multiplication.
#[cfg(feature = "alloc")]
fn integer(digits: &str) -> Result<crate::BigUint, ConversionError> {
    crate::Coeff::from_text(digits.as_bytes(), digits.len())
        .map(|n| n.big())
        .ok_or(ConversionError::Invalid)
}

#[cfg(feature = "alloc")]
impl FromStr for super::Rational {
    type Err = ConversionError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let (neg, a, b) = split(s)?;
        let n = crate::BigInt::from(integer(a)?);
        let d = integer(b)?;
        Self::from_ratio(if neg { -n } else { n }, d)
    }
}

#[cfg(feature = "alloc")]
mod decimal;
