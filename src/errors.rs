//! Errors shared by all decimal representations.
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
