//! The common decimal API and its implementations for concrete formats.
//!
//! Start in number for operands, conversion and the DecimalMath bounds.
//! Capabilities separates floating, interchange and fixed-point contracts.
//! Inherent methods expose operations on concrete types in constant expressions.
//! Keep those paths consistent with the runtime trait implementations.

pub(crate) mod capabilities;
pub(crate) mod const_convert;
pub(crate) mod decompose;
pub(crate) mod fused;
pub(crate) mod inherent;
pub(crate) mod inspect;
pub(crate) mod integer;
pub(crate) mod number;
pub(crate) mod operators;
pub(crate) mod order;
pub(crate) mod polynomial;
pub(crate) mod primitive;
pub(crate) mod radicals;
pub(crate) mod round;
pub(crate) mod spacing;
