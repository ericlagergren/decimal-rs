//! Steps of the final rounding.
//!
//! [`places`] chooses the number of digits to drop, [`cut`] drops them and
//! rounds once, and [`topped`] applies the upper exponent limit. [`round`]
//! combines them.
#![expect(
    clippy::indexing_slicing,
    reason = "each table index is bounded by the precision, as documented at its use"
)]

use core::cmp::Ordering;

use super::super::{kernel::Layout, rounding::conditions};
use crate::{
    Rounding, Status,
    limbs::{
        Pair, add, digits, double, increments, is_zero, mul_low, split, split_far, sub, sub_pair,
        word,
    },
};

/// The number (m + t) × 10^e, where 0 < t < 1 if there is a tail, and t = 0
/// otherwise.
///
/// A tail needs a nonzero m with explicit guard digits, so that rounding
/// drops at least one digit of m. The exponent stays 2^22 away from the ends
/// of an i64.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Unrounded<const M: usize> {
    /// Sign, including the sign of zero.
    pub(crate) neg: bool,
    /// Magnitude.
    pub(crate) m: Pair<M>,
    /// Exponent.
    pub(crate) e: i64,
    /// Whether a positive fraction follows the magnitude.
    pub(crate) tail: bool,
}

/// A number that fits the format.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Rounded<const N: usize> {
    /// Sign, including the sign of zero.
    pub(crate) neg: bool,
    /// Whether the number is an infinity. Its other fields are then zero.
    pub(crate) infinite: bool,
    /// At most P digits.
    pub(crate) coeff: [u64; N],
    /// Exponent from Etiny through Etop.
    pub(crate) e: i64,
}

impl<const N: usize> Rounded<N> {
    /// A finite number.
    #[inline]
    pub(super) const fn finite(neg: bool, coeff: [u64; N], e: i64) -> Self {
        Self {
            neg,
            infinite: false,
            coeff,
            e,
        }
    }
}

/// Exponent limits of a format.
pub(super) struct Range<T, const N: usize>(T);

impl<T: Layout<N>, const N: usize> Range<T, N> {
    /// Smallest quantum exponent.
    pub(super) const LOW: i64 = -T::BIAS;
    /// Largest quantum exponent.
    pub(super) const HIGH: i64 = T::TOP - T::BIAS;
    /// Smallest exponent at which every nonzero coefficient is normal.
    pub(super) const NORMAL: i64 = 1 - T::EMAX;
}

/// Low limbs of a machine integer. The others are zero.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn native<const N: usize>(x: u128) -> [u64; N] {
    let mut z = word(x as u64);
    if N > 1 {
        z[1] = (x >> 64) as u64;
    }
    z
}

/// Extend with zeros, or drop high limbs that are zero.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn resize<const M: usize, const N: usize>(a: [u64; M]) -> [u64; N] {
    let (mut z, mut i) = ([0; N], 0);
    while i < M && i < N {
        z[i] = a[i];
        i += 1;
    }
    z
}

/// [`round`] if the number already fits and is not subnormal, or else None.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn fitted<T: Layout<N>, const N: usize>(
    x: &Unrounded<N>,
) -> Option<(Rounded<N>, Status)> {
    if x.tail
        || x.e < Range::<T, N>::NORMAL
        || x.e > Range::<T, N>::HIGH
        || !is_zero(&x.m.1)
        || !sub(x.m.0, T::LIMIT, false).1
    {
        return None;
    }
    Some((Rounded::finite(x.neg, x.m.0, x.e), Status::EMPTY))
}

/// [`round`] if the number has more than P digits and the result is away from
/// the exponent limits, or else None. Keep this code and its stack frame out
/// of the path of numbers that fit.
#[inline(never)]
pub(super) const fn shortened<T, C, const N: usize, const M: usize>(
    x: Unrounded<M>,
    r: Rounding,
) -> Option<(Rounded<N>, Status)>
where
    T: Layout<N>,
    C: Layout<M>,
{
    let excess = digits(x.m, C::TEN) as i64 - T::P as i64;
    let e = x.e + excess;
    // A coefficient of P digits is normal even at Etiny. Leave room for a
    // carry at the top.
    if excess <= 0 || e < Range::<T, N>::LOW || e >= Range::<T, N>::HIGH {
        return None;
    }
    let (q, lost) = cut::<C, M>(x, excess, r);
    Some(regular::<T, N>(x.neg, resize(q), e, lost))
}

/// Finish a rounded coefficient from 10^(P - 1) through 10^P, with an
/// exponent from Etiny through Etop - 1. At least one digit was dropped.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn regular<T: Layout<N>, const N: usize>(
    neg: bool,
    q: [u64; N],
    e: i64,
    lost: bool,
) -> (Rounded<N>, Status) {
    let (coeff, e) = carried::<T, N>(q, e);
    let flags = if lost {
        Status(Status::ROUNDED.0 | Status::INEXACT.0)
    } else {
        Status::ROUNDED
    };
    (Rounded::finite(neg, coeff, e), flags)
}

/// Move 10^P to the next decade. Any other coefficient is below it.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn carried<T: Layout<N>, const N: usize>(q: [u64; N], e: i64) -> ([u64; N], i64) {
    if is_zero(&sub(q, T::LIMIT, false).0) {
        (T::DECADE, e + 1)
    } else {
        (q, e)
    }
}

/// The least number of places, from zero, that leaves at most P digits and
/// an exponent of at least Etiny.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn places<T: Layout<N>, const N: usize>(len: i64, e: i64) -> i64 {
    let excess = len - T::P as i64;
    let below = Range::<T, N>::LOW - e;
    let n = if excess > below { excess } else { below };
    if n > 0 { n } else { 0 }
}

/// Divide by 10^places. Return the quotient and whether the remainder is zero,
/// below half of the divisor and equal to half of it.
///
/// The number of places is positive and has a table entry in C. The quotient
/// is below 10^P for the largest precision P that shares the tables.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn divided<C: Layout<M>, const M: usize>(
    m: Pair<M>,
    places: usize,
) -> ([u64; M], bool, bool, bool) {
    if places < C::CUT.len() {
        let t = &C::CUT[places];
        let (q, rem) = split(m, t);
        let (gap, below) = sub(double(rem, false).0, t.divisor, false);
        return (q, is_zero(&rem), below, is_zero(&gap));
    }
    let d = &C::TEN[places];
    let (q, rem) = split_far(m, &C::FAR[places - C::FIRST], d);
    let (lo, carry) = double(rem.0, false);
    let (gap, below) = sub_pair((lo, double(rem.1, carry).0), d);
    let exact = is_zero(&rem.0) && is_zero(&rem.1);
    (q, exact, below, is_zero(&gap.0) && is_zero(&gap.1))
}

/// Drop places from a nonzero number and round once. Also report whether the
/// discarded part was nonzero.
///
/// At least one place is dropped, and the quotient is below 10^P for the
/// precision P of C.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn cut<C: Layout<M>, const M: usize>(
    x: Unrounded<M>,
    places: i64,
    r: Rounding,
) -> ([u64; M], bool) {
    let most = (C::FIRST + C::FAR.len() - 1) as i64;
    let (mut m, mut left, mut lost) = (x.m, places, x.tail);
    if left > most {
        // The remainder joins the tail, since at least one place is left. No
        // magnitude has more than 16 digits above the largest cut.
        let (q, exact, ..) = divided::<C, M>(m, most as usize);
        lost |= !exact;
        m = (q, [0; M]);
        left -= most;
        if left > most {
            // A nonzero number far below a tenth of a unit.
            let up = increments(x.neg, &[0; M], true, false, r);
            return (word(up as u64), true);
        }
    }
    let (q, exact, below, tie) = divided::<C, M>(m, left as usize);
    // Half a unit is an integer, so that a tail matters only to a tie.
    let tie = tie && !lost;
    lost |= !exact;
    let up = lost && increments(x.neg, &q, below, tie, r);
    (add(q, [0; M], up).0, lost)
}

/// Round to the precision and the exponent range of T, once. The tables of C
/// divide the magnitude. C has at least the precision of T, and can be T.
///
/// The conditions of [`Unrounded`] hold. The result and all flags are those
/// of the exact number. Callers first try a shorter path for results away
/// from the exponent limits.
#[cold]
#[inline(never)]
pub(crate) const fn round<T, C, const N: usize, const M: usize>(
    x: Unrounded<M>,
    r: Rounding,
) -> (Rounded<N>, Status)
where
    T: Layout<N>,
    C: Layout<M>,
{
    let (low, high) = (Range::<T, N>::LOW, Range::<T, N>::HIGH);
    if is_zero(&x.m.0) && is_zero(&x.m.1) {
        debug_assert!(!x.tail);
        let e = if x.e < low {
            low
        } else if x.e > high {
            high
        } else {
            x.e
        };
        let flags = conditions(e != x.e, false, false, false, false);
        return (Rounded::finite(x.neg, [0; N], e), flags);
    }
    let len = digits(x.m, C::TEN) as i64;
    let tiny = x.e + len - 1 < 1 - T::EMAX;
    let n = places::<T, N>(len, x.e);
    debug_assert!(n > 0 || !x.tail);
    let (q, lost) = if n == 0 {
        (x.m.0, false)
    } else {
        cut::<C, M>(x, n, r)
    };
    let (q, e) = carried::<T, N>(resize(q), x.e + n);
    let Some((coeff, z)) = topped::<T, N>(q, e) else {
        let z = if r.increment(x.neg, 9, Ordering::Greater) {
            Rounded {
                infinite: true,
                ..Rounded::finite(x.neg, [0; N], 0)
            }
        } else {
            Rounded::finite(x.neg, sub(T::LIMIT, word(1), false).0, high)
        };
        return (z, conditions(false, n > 0, lost, tiny, true));
    };
    // A zero left by underflow is at the lower limit.
    let clamped = z != e || is_zero(&coeff);
    let flags = conditions(clamped, n > 0, lost, tiny, false);
    (Rounded::finite(x.neg, coeff, z), flags)
}

/// Lower the exponent to Etop by appending zeros. None if the coefficient
/// then has more than P digits. A coefficient above Etop is nonzero.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn topped<T: Layout<N>, const N: usize>(q: [u64; N], e: i64) -> Option<([u64; N], i64)> {
    let zeros = e - Range::<T, N>::HIGH;
    if zeros <= 0 {
        return Some((q, e));
    }
    let len = digits((q, [0; N]), T::TEN) as i64;
    if len + zeros > T::P as i64 {
        return None;
    }
    // One digit leaves room for at most P - 1 zeros.
    Some((mul_low(q, T::TEN[zeros as usize].0), Range::<T, N>::HIGH))
}
