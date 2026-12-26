//! Parameters and tables of the interchange widths.

use crate::limbs::{Far, Pair, Reciprocal};

/// Parameters of one storage width, all derived from K.
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub trait Layout<const N: usize> {
    /// Storage bits.
    const K: u32;
    /// Precision in digits.
    const P: usize = (9 * Self::K / 32 - 2) as usize;
    /// Exponent field, including the two bits of the combination field.
    const W: u32 = Self::K / 16 + 6;
    /// Largest adjusted exponent.
    const EMAX: i64 = 3 << (Self::K / 16 + 3);
    /// Largest biased quantum exponent.
    const TOP: i64 = 2 * Self::EMAX - 1;
    /// Negated smallest quantum exponent.
    const BIAS: i64 = Self::EMAX + Self::P as i64 - 2;
    /// Smallest quantum exponent.
    const LOW: i64 = 2 - Self::EMAX - Self::P as i64;
    /// Largest quantum exponent.
    const HIGH: i64 = Self::TOP - Self::BIAS;
    /// Smallest exponent at which every nonzero coefficient is normal.
    const NORMAL: i64 = 1 - Self::EMAX;
    /// Declets below the leading digit.
    const DECLETS: u32 = (Self::P as u32 - 1) / 3;
    /// Powers of ten, at least through 10^(2 P + 3).
    const TEN: &'static [Pair<N>];
    /// Reciprocals for cuts of at most P + 2 digits.
    const CUT: &'static [Reciprocal<N>];
    /// Reciprocals for cuts from [`Self::FIRST`] to 2 P - 1 digits.
    const FAR: &'static [Far<N>];
    /// Smallest cut in [`Self::FAR`], at most P.
    const FIRST: usize;
    /// One past the largest coefficient, as an immediate operand.
    const LIMIT: [u64; N];
    /// Smallest coefficient with P digits.
    const DECADE: [u64; N];
}

/// Widths with the same limb count share the tables. The first two numbers
/// after the limb count are the smallest and the largest precision.
macro_rules! layouts {
    ($n:literal, $first:literal, $p:literal: $($name:ident $k:literal),+) => {
        const _: () = {
            const TEN: &[$crate::limbs::Pair<$n>] =
                <$crate::limbs::Limbs as $crate::limbs::Tables<$n>>::TEN;
            const CUT: [$crate::limbs::Reciprocal<$n>; $p + 3] = $crate::limbs::reciprocals($p);
            const FAR: [$crate::limbs::Far<$n>; 2 * $p - $first] = $crate::limbs::far($p, $first, TEN);
            $(
                #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
                impl Layout<$n> for $name {
                    const K: u32 = $k;
                    #[cfg_attr(verus_keep_ghost, verifier::external_body)]
                    const TEN: &'static [$crate::limbs::Pair<$n>] = TEN;
                    #[cfg_attr(verus_keep_ghost, verifier::external_body)]
                    const CUT: &'static [$crate::limbs::Reciprocal<$n>] = &CUT;
                    #[cfg_attr(verus_keep_ghost, verifier::external_body)]
                    const FAR: &'static [$crate::limbs::Far<$n>] = &FAR;
                    const FIRST: usize = $first;
                    #[cfg_attr(verus_keep_ghost, verifier::external_body)]
                    const LIMIT: [u64; $n] = TEN[Self::P].0;
                    #[cfg_attr(verus_keep_ghost, verifier::external_body)]
                    const DECADE: [u64; $n] = TEN[Self::P - 1].0;
                }
                const _: () = {
                    let p = <$name as Layout<$n>>::P;
                    assert!($k % 32 == 0 && ($k as u32).div_ceil(64) == $n);
                    assert!($first <= p && p <= $p);
                    // Exponents and their pairwise sums must fit signed i64.
                    assert!(<$name as Layout<$n>>::W <= 62);
                };
            )+
        };
        $(
            #[doc = concat!("The ", stringify!($k), "-bit formats.")]
            #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
            pub(crate) struct $name;
        )+
    };
}
#[cfg(test)]
pub(super) use layouts;
layouts!(1, 7, 16: K32 32, K64 64);
layouts!(2, 25, 34: K96 96, K128 128);
layouts!(4, 70, 70: K256 256);

// Verus shows the bodies of these constants only to these modules.
#[cfg(verus_keep_ghost)]
#[path = "../../../../../proofs/limb_limits.rs"]
mod limits;
#[cfg(verus_keep_ghost)]
#[path = "../../../../../proofs/limb_layouts.rs"]
pub(crate) mod proofs;

#[cfg(test)]
mod tests;
