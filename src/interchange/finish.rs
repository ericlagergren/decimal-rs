//! Final rounding on limbs, for a magnitude of any length and exponent.
//!
//! The magnitude and the result can have different limb counts. The tables of
//! a second layout then divide the magnitude.

mod steps;

use self::steps::{Range, native, regular, resize, shortened};
pub(super) use self::steps::{Rounded, Unrounded, round};
use super::{
    Decoded, Fields, Kind, Rounding, Status,
    kernel::{K128, K256, Layout},
    narrow::rounded,
    wide::Bits256,
};
use crate::{
    bounded::{Value, compact::compact_digits, greater, power},
    limbs::is_zero,
    traits::integer::extend,
};

impl Decoded {
    /// Fields of a rounded number of one or two limbs.
    #[inline]
    const fn rounded<const N: usize>(x: Rounded<N>) -> Self {
        if x.infinite {
            return Self::special(x.neg, Kind::Infinite);
        }
        let [a, b] = resize(x.coeff);
        Self::finite(x.neg, a as u128 | (b as u128) << 64, x.e)
    }

    /// Round an intermediate of up to 512 bits.
    #[inline]
    pub(super) const fn round_value<T: Layout<N>, const N: usize>(
        v: &Value,
        r: Rounding,
    ) -> (Self, Status) {
        match value::<T, N>(v, r) {
            Some((x, flags)) => (Self::rounded(x), flags),
            None => Self::round_rare::<T, N>(v, r),
        }
    }

    /// Round an exact number of up to 128 bits.
    #[inline]
    pub(super) const fn round_short<T: Layout<N>, const N: usize>(
        neg: bool,
        m: u128,
        e: i64,
        r: Rounding,
    ) -> (Self, Status) {
        match compact::<T, N>(neg, m, e, r) {
            Some((x, flags)) => (Self::rounded(x), flags),
            None => Self::round_rare::<T, N>(&Value::new(neg, extend(m), e), r),
        }
    }

    /// Results next to the exponent limits. The rounding itself is out of
    /// line.
    #[cold]
    #[inline]
    pub(super) const fn round_rare<T: Layout<N>, const N: usize>(
        v: &Value,
        r: Rounding,
    ) -> (Self, Status) {
        let (x, flags) = round_value::<T, N>(v, r);
        (Self::rounded(x), flags)
    }
}

/// Most wide numbers fit. Their coefficient goes straight to the fields,
/// without a copy in the rounded form.
impl Fields {
    /// Fields of a rounded number.
    #[inline]
    const fn rounded<const N: usize>(x: Rounded<N>) -> Self {
        if x.infinite {
            return Self::special(x.neg, Kind::Infinite);
        }
        Self::new(x.neg, Bits256::from_limbs(resize(x.coeff)), x.e)
    }

    /// Round an intermediate of up to 512 bits.
    #[inline]
    pub(super) const fn round_value<T: Layout<N>, const N: usize>(
        v: &Value,
        r: Rounding,
    ) -> (Self, Status) {
        // The comparison leaves the low limbs in memory, so that they reach the
        // word in one piece. The test of the tail also keeps its load apart from
        // that of the sign. A load that spans two stores would stall.
        if v.tail || !greater(const { power(T::P) }, v.m) {
            return Self::round_long::<T, N>(v, r);
        }
        if v.e < Range::<T, N>::NORMAL || v.e > Range::<T, N>::HIGH {
            return Self::round_rare::<T, N>(v, r);
        }
        let [a, b, c, d, ..] = v.m.into_limbs();
        (
            Self::new(v.neg, Bits256::from_limbs([a, b, c, d]), v.e),
            Status::EMPTY,
        )
    }

    /// Round an exact number of up to 128 bits, which fits.
    #[inline]
    pub(super) const fn round_short<T: Layout<N>, const N: usize>(
        neg: bool,
        m: u128,
        e: i64,
        r: Rounding,
    ) -> (Self, Status) {
        if e < Range::<T, N>::NORMAL || e > Range::<T, N>::HIGH {
            return Self::round_rare_short::<T, N>(neg, m, e, r);
        }
        (Self::finite(neg, m, e), Status::EMPTY)
    }

    /// Numbers with more than P digits. In line, the limbs that the caller has
    /// read go on in registers.
    #[inline]
    const fn round_long<T: Layout<N>, const N: usize>(v: &Value, r: Rounding) -> (Self, Status) {
        let (neg, e, tail) = (v.neg, v.e, v.tail);
        let [a, b, c, d, high @ ..] = v.m.into_limbs();
        let m = ([a, b, c, d], high);
        match shortened::<T, K256, N, 4>(Unrounded { neg, m, e, tail }, r) {
            Some((x, flags)) => (Self::rounded(x), flags),
            None => Self::round_rare::<T, N>(v, r),
        }
    }

    /// [`Self::round_short`] next to the exponent limits. The number stays in
    /// registers until it has the form that the rounding takes.
    #[cold]
    #[inline(never)]
    const fn round_rare_short<T: Layout<N>, const N: usize>(
        neg: bool,
        m: u128,
        e: i64,
        r: Rounding,
    ) -> (Self, Status) {
        let m = (native(m), [0; 4]);
        let tail = false;
        let (x, flags) = round::<T, K256, N, 4>(Unrounded { neg, m, e, tail }, r);
        (Self::rounded(x), flags)
    }

    /// Results next to the exponent limits.
    #[cold]
    #[inline(never)]
    pub(super) const fn round_rare<T: Layout<N>, const N: usize>(
        v: &Value,
        r: Rounding,
    ) -> (Self, Status) {
        let (x, flags) = round_value::<T, N>(v, r);
        (Self::rounded(x), flags)
    }
}

/// Round an intermediate of up to 512 bits.
///
/// The conditions of [`Unrounded`] hold for the value.
#[inline]
const fn round_value<T: Layout<N>, const N: usize>(v: &Value, r: Rounding) -> (Rounded<N>, Status) {
    let (neg, e, tail) = (v.neg, v.e, v.tail);
    let [a, b, c, d, high @ ..] = v.m.into_limbs();
    if N <= 2 && is_zero(&high) {
        let m = ([a, b], [c, d]);
        return round::<T, K128, N, 2>(Unrounded { neg, m, e, tail }, r);
    }
    let m = ([a, b, c, d], high);
    round::<T, K256, N, 4>(Unrounded { neg, m, e, tail }, r)
}

/// [`round_value`] for a format of up to 128 bits, away from the exponent
/// limits, or None.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn value<T: Layout<N>, const N: usize>(
    v: &Value,
    r: Rounding,
) -> Option<(Rounded<N>, Status)> {
    let (neg, e, tail) = (v.neg, v.e, v.tail);
    let [a, b, c, d, high @ ..] = v.m.into_limbs();
    if is_zero(&high) {
        if c | d == 0 && !tail {
            return compact::<T, N>(neg, a as u128 | (b as u128) << 64, e, r);
        }
        let m = ([a, b], [c, d]);
        return shortened::<T, K128, N, 2>(Unrounded { neg, m, e, tail }, r);
    }
    let m = ([a, b, c, d], high);
    shortened::<T, K256, N, 4>(Unrounded { neg, m, e, tail }, r)
}

/// [`value`] for an exact number of up to 128 bits.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn compact<T: Layout<N>, const N: usize>(
    neg: bool,
    m: u128,
    e: i64,
    r: Rounding,
) -> Option<(Rounded<N>, Status)> {
    if m < const { 10u128.saturating_pow(T::P as u32) } {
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
