//! Traits from other crates, each behind a feature named after its package.
//! Derived traits are on the type definitions instead.

#[cfg(feature = "arbitrary")]
mod arbitrary;
#[cfg(feature = "ctutils")]
mod ctutils;
#[cfg(feature = "num-traits")]
mod num_traits;
#[cfg(feature = "postgres-types")]
mod postgres_types;
#[cfg(feature = "proptest")]
mod proptest;
#[cfg(any(feature = "arbitrary", feature = "proptest"))]
mod sample;
#[cfg(feature = "zeroize")]
mod zeroize;
