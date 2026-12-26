//! Optional trait implementations grouped by dependency.
//!
//! Each module follows the Cargo feature named for its upstream crate.
//! Layout derives live with the corresponding type definitions. Database
//! drivers share the PostgreSQL scalar conversion rules so an exactness
//! failure has the same meaning across drivers.

#[cfg(feature = "arbitrary")]
mod arbitrary;
#[cfg(feature = "ctutils")]
mod ctutils;
#[cfg(feature = "diesel")]
mod diesel;
#[cfg(feature = "num-traits")]
mod num_traits;
#[cfg(feature = "postgres-types")]
mod postgres_types;
#[cfg(feature = "proptest")]
mod proptest;
#[cfg(feature = "rand")]
mod rand;
#[cfg(any(feature = "arbitrary", feature = "proptest"))]
mod sample;
#[cfg(feature = "sqlx")]
mod sqlx;
#[cfg(feature = "zeroize")]
mod zeroize;
