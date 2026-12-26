//! Failures that prevent a checked operation from returning a value.
//!
//! ConversionError distinguishes a change in value from a range failure.
//! ParseError covers invalid floating input. With allocation enabled,
//! ExactDivisionError also distinguishes a repeating quotient from a limit.
use core::fmt;

/// Cause of a failed conversion.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub enum ConversionError {
    /// Value outside the destination range.
    Range,

    /// The destination cannot represent the result exactly.
    Inexact,

    /// Destination does not support this special value.
    NonFinite,

    /// Invalid literal or reserved bits.
    Invalid,

    /// Zero divisor.
    DivisionByZero,
}

impl fmt::Display for ConversionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Range => "decimal out of range",
            Self::Inexact => "inexact conversion",
            Self::NonFinite => "non-finite decimal",
            Self::Invalid => "invalid decimal encoding",
            Self::DivisionByZero => "division by zero",
        })
    }
}

impl core::error::Error for ConversionError {}

/// A malformed literal or an unsupported exponent.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct ParseError;

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid decimal literal")
    }
}

impl core::error::Error for ParseError {}

/// Reason that two arbitrary-precision decimals have no available exact quotient.
#[cfg(feature = "alloc")]
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub enum ExactDivisionError {
    /// At least one input is an infinity or NaN.
    NonFinite,
    /// A finite dividend has a zero divisor, including zero divided by zero.
    DivisionByZero,
    /// The reduced denominator has a prime factor other than two or five.
    NonTerminating,
    /// The calculation exceeds the supported precision or exponent range.
    Limit,
}

#[cfg(feature = "alloc")]
impl fmt::Display for ExactDivisionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NonFinite => "non-finite division operand",
            Self::DivisionByZero => "division by zero",
            Self::NonTerminating => "nonterminating decimal quotient",
            Self::Limit => "exact decimal quotient exceeds arithmetic limits",
        })
    }
}

#[cfg(feature = "alloc")]
impl core::error::Error for ExactDivisionError {}
