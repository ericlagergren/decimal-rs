//! Powers of ten that every type with the same limb count shares.

use crate::limbs::{Divisor, Pair};

/// Tables that every type with the same limb count shares.
pub(crate) trait Tables<const N: usize> {
    /// All powers of ten below 2^(128 N).
    const TEN: &'static [Pair<N>];
    /// All powers of ten below 2^(64 N), prepared for division.
    const DIVISORS: &'static [Divisor<N>];
}

/// Implements [`Tables`].
pub(crate) struct Limbs;

/// Declare the tables of one limb count. The compiler rejects a table that
/// is too long, and an assertion one that is too short.
macro_rules! tables {
    ($n:literal, $powers:literal, $divisors:literal) => {
        impl $crate::limbs::Tables<$n> for $crate::limbs::Limbs {
            const TEN: &'static [$crate::limbs::Pair<$n>] = &{
                const TABLE: [$crate::limbs::Pair<$n>; $powers] = $crate::limbs::powers();
                assert!($crate::limbs::scale(TABLE[$powers - 1].1, 10, 9).1 != 0);
                TABLE
            };
            const DIVISORS: &'static [$crate::limbs::Divisor<$n>] =
                &$crate::limbs::Divisor::table::<$divisors>();
        }
    };
}
#[cfg(test)]
pub(crate) use tables;
tables!(1, 39, 20);
tables!(2, 78, 39);
tables!(4, 155, 78);
