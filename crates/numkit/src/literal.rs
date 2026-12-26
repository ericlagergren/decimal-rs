//! Streaming input and output for bounded decimal representations.

pub(crate) mod format;
pub(crate) mod parse;

pub(crate) use self::{
    format::{Buffer, display, finite, scientific, scientific_finite, special},
    parse::{general, short, short_runtime},
};
