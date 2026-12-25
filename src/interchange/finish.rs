//! Final rounding on limbs, for a magnitude of any length and exponent.
//!
//! The magnitude and the result can have different limb counts. The tables of
//! a second layout then divide the magnitude.

mod steps;

use self::steps::{Range, fitted, native, regular, resize, shortened};
pub(super) use self::steps::{Rounded, Unrounded, round};
use super::{
    Decoded, Fields, Kind, Rounding, Status,
    kernel::{K128, K256, Layout},
    narrow::rounded,
    wide::Bits256,
};
use crate::{
    bounded::{Value, compact::compact_digits},
    limbs::is_zero,
};

impl Decoded {
    /// Fields of a rounded number of one or two limbs.
    #[inline]
    pub(super) const fn rounded<const N: usize>(x: Rounded<N>) -> Self {
        if x.infinite {
            return Self::special(x.neg, Kind::Infinite);
        }
        let [a, b] = resize(x.coeff);
        Self::finite(x.neg, a as u128 | (b as u128) << 64, x.e)
    }
}

impl Fields {
    /// Fields of a rounded number.
    #[inline]
    pub(super) const fn rounded(x: Rounded<4>) -> Self {
        if x.infinite {
            return Self::special(x.neg, Kind::Infinite);
        }
        Self::new(x.neg, Bits256::from_limbs(x.coeff), x.e)
    }
}

/// Round an intermediate of up to 512 bits.
///
/// The conditions of [`Unrounded`] hold for the value.
#[inline]
pub(super) const fn round_value<T: Layout<N>, const N: usize>(
    v: &Value,
    r: Rounding,
) -> (Rounded<N>, Status) {
    let (neg, e, tail) = (v.neg, v.e, v.tail);
    let [a, b, c, d, high @ ..] = v.m.into_limbs();
    if N <= 2 && is_zero(&high) {
        let m = ([a, b], [c, d]);
        return round::<T, K128, N, 2>(Unrounded { neg, m, e, tail }, r);
    }
    let m = ([a, b, c, d], high);
    round::<T, K256, N, 4>(Unrounded { neg, m, e, tail }, r)
}

/// [`round_value`] away from the exponent limits, or None.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn value<T: Layout<N>, const N: usize>(
    v: &Value,
    r: Rounding,
) -> Option<(Rounded<N>, Status)> {
    let (neg, e, tail) = (v.neg, v.e, v.tail);
    let [a, b, c, d, high @ ..] = v.m.into_limbs();
    if N <= 2 && is_zero(&high) {
        if c | d == 0 && !tail {
            return compact::<T, N>(neg, a as u128 | (b as u128) << 64, e, r);
        }
        let m = ([a, b], [c, d]);
        return shortened::<T, K128, N, 2>(Unrounded { neg, m, e, tail }, r);
    }
    if N > 2 {
        let m = (resize([a, b, c, d]), resize(high));
        if let Some(z) = fitted::<T, N>(&Unrounded { neg, m, e, tail }) {
            return Some(z);
        }
    }
    let m = ([a, b, c, d], high);
    shortened::<T, K256, N, 4>(Unrounded { neg, m, e, tail }, r)
}

/// [`value`] for an exact number of up to 128 bits.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn compact<T: Layout<N>, const N: usize>(
    neg: bool,
    m: u128,
    e: i64,
    r: Rounding,
) -> Option<(Rounded<N>, Status)> {
    // Every number of 128 bits fits four limbs.
    if N > 2 || m < const { if N > 2 { 0 } else { 10u128.pow(T::P as u32) } } {
        if e < Range::<T, N>::NORMAL || e > Range::<T, N>::HIGH {
            return None;
        }
        return Some((Rounded::finite(neg, native(m), e), Status::EMPTY));
    }
    // From 1 through 32 places, with a quotient of at most 34 digits.
    let places = compact_digits(m) - T::P;
    let e = e + places as i64;
    if e < Range::<T, N>::LOW || e >= Range::<T, N>::HIGH {
        return None;
    }
    let (q, lost) = rounded(neg, m, places, r);
    Some(regular::<T, N>(neg, native(q), e, lost))
}

#[cfg(test)]
mod tests;
