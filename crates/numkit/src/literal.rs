//! Shared text conversion for bounded decimal formats.
//!
//! Parsing handles the input digits before a destination applies its own
//! range and rounding rules. Formatting streams the coefficient and exponent
//! to a writer without requiring a heap-backed string.

pub(crate) mod format;
pub(crate) mod parse;

pub(crate) use self::{
    format::{Buffer, display, finite, scientific, scientific_finite, special},
    parse::{general, short, short_runtime},
};
