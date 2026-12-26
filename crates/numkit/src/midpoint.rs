//! Rounding decisions shared by the compact fixed-point kernels.
//!
//! Compare a proper remainder with its complement to locate the midpoint
//! without doubling a full-width integer. Keep this logic independent of
//! allocation so the verifier can check the production functions directly.

use core::cmp::Ordering;

#[cfg(verus_keep_ghost)]
use vstd::prelude::{
    SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecOrd, int, verus_spec,
    verus_verify,
};

/// Compare the remainder to half without doubling a possibly full-width integer.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires r < divisor,
    ensures
        (result == Ordering::Less) == (2 * (r as int) < divisor as int),
        (result == Ordering::Equal) == (2 * (r as int) == divisor as int),
        (result == Ordering::Greater) == (2 * (r as int) > divisor as int),
))]
pub(crate) const fn compare_half(r: u128, divisor: u128) -> Ordering {
    let complement = divisor - r;
    if r < complement {
        Ordering::Less
    } else if r == complement {
        Ordering::Equal
    } else {
        Ordering::Greater
    }
}

/// Selects the direction of rounding when digits are discarded.
///
/// For an exact result, none of these modes changes the value.
/// For a negative result, rounding up in magnitude makes the
/// result more negative.
#[derive(Copy, Clone, Debug, Default, Eq, PartialEq)]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Rounding {
    /// IEEE 754 `roundTiesToEven`.
    ///
    /// Choose nearest, breaking ties toward an even last digit.
    #[default]
    HalfEven,

    /// IEEE 754 `roundTiesToAway`.
    ///
    /// Choose nearest, breaking ties away from zero.
    HalfUp,

    /// No IEEE 754 equivalent.
    ///
    /// Choose nearest, breaking ties toward zero.
    HalfDown,

    /// No IEEE 754 equivalent.
    ///
    /// Choose nearest, breaking ties toward positive infinity. This is
    /// `halfCeil` in ECMA-402. Both 2.5 and 3.4 round to 3, and −2.5 to −2.
    HalfCeiling,

    /// No IEEE 754 equivalent.
    ///
    /// Choose nearest, breaking ties toward negative infinity. This is
    /// `halfFloor` in ECMA-402. Both 2.5 and 1.6 round to 2, and −2.5 to −3.
    HalfFloor,

    /// IEEE 754 `roundTowardZero`.
    ///
    /// Toward zero.
    Down,

    /// No IEEE 754 equivalent.
    ///
    /// Away from zero.
    Up,

    /// IEEE 754 `roundTowardPositive`.
    ///
    /// Toward positive infinity.
    Ceiling,

    /// IEEE 754 `roundTowardNegative`.
    ///
    /// Toward negative infinity.
    Floor,

    /// No IEEE 754 equivalent.
    ///
    /// Away from zero if truncation leaves 0 or 5 as the last digit.
    ZeroFiveUp,
}

impl Rounding {
    /// Decide whether an inexact result needs a unit added to its magnitude.
    #[cfg_attr(verus_keep_ghost, verus_spec(inc =>
        requires last < 10,
        ensures inc == match self {
            Rounding::HalfEven => half == Ordering::Greater ||
                (half == Ordering::Equal && (last == 1 || last == 3 || last == 5 || last == 7 || last == 9)),
            Rounding::HalfUp => half == Ordering::Greater || half == Ordering::Equal,
            Rounding::HalfDown => half == Ordering::Greater,
            Rounding::HalfCeiling => half == Ordering::Greater || (half == Ordering::Equal && !negative),
            Rounding::HalfFloor => half == Ordering::Greater || (half == Ordering::Equal && negative),
            Rounding::Up => true, Rounding::Down => false,
            Rounding::Ceiling => !negative, Rounding::Floor => negative,
            Rounding::ZeroFiveUp => last % 5 == 0,
        },
    ))]
    pub(crate) const fn increment(self, negative: bool, last: u8, half: Ordering) -> bool {
        match self {
            Self::HalfEven => {
                matches!(half, Ordering::Greater)
                    || (matches!(half, Ordering::Equal) && last % 2 == 1)
            }
            Self::HalfUp => !matches!(half, Ordering::Less),
            Self::HalfDown => matches!(half, Ordering::Greater),
            Self::HalfCeiling => {
                matches!(half, Ordering::Greater) || (matches!(half, Ordering::Equal) && !negative)
            }
            Self::HalfFloor => {
                matches!(half, Ordering::Greater) || (matches!(half, Ordering::Equal) && negative)
            }
            Self::Up => true,
            Self::Down => false,
            Self::Floor => negative,
            Self::Ceiling => !negative,
            Self::ZeroFiveUp => matches!(last, 0 | 5),
        }
    }
}

/// Return the rounded magnitude or None when the rounded integer overflows.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires r < divisor,
    ensures ({
        let twice = 2 * (r as int);
        let d = divisor as int;
        let round_up = r != 0 && match mode {
            Rounding::HalfEven => twice > d || (twice == d && q % 2 == 1),
            Rounding::HalfUp => twice >= d,
            Rounding::HalfDown => twice > d,
            Rounding::HalfCeiling => twice > d || (twice == d && !negative),
            Rounding::HalfFloor => twice > d || (twice == d && negative),
            Rounding::Down => false, Rounding::Up => true,
            Rounding::Floor => negative, Rounding::Ceiling => !negative,
            Rounding::ZeroFiveUp => q % 5 == 0,
        };
        let exact = (q as int) + if round_up { 1int } else { 0int };
        match result {
            Some(n) => n as int == exact,
            None => exact > u128::MAX as int,
        }
    }),
))]
pub(crate) const fn round_parts(
    q: u128,
    r: u128,
    divisor: u128,
    negative: bool,
    mode: Rounding,
) -> Option<u128> {
    let inc = r != 0 && mode.increment(negative, (q % 10) as u8, compare_half(r, divisor));
    if inc { q.checked_add(1) } else { Some(q) }
}

/// Division of a nonnegative magnitude with a nonzero divisor.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires b > 0,
    ensures ({
        let q = (a as int) / (b as int);
        let r = (a as int) % (b as int);
        let d = b as int;
        let round_up = r != 0 && match mode {
            Rounding::HalfEven => 2*r > d || (2*r == d && q % 2 == 1),
            Rounding::HalfUp => 2*r >= d,
            Rounding::HalfDown => 2*r > d,
            Rounding::HalfCeiling => 2*r > d || (2*r == d && !negative),
            Rounding::HalfFloor => 2*r > d || (2*r == d && negative),
            Rounding::Down => false, Rounding::Up => true,
            Rounding::Floor => negative, Rounding::Ceiling => !negative,
            Rounding::ZeroFiveUp => q % 5 == 0,
        };
        let exact = q + if round_up { 1int } else { 0int };
        match result {
            Some(n) => n as int == exact,
            None => exact > u128::MAX as int,
        }
    }),
))]
pub(crate) const fn rounded_div(a: u128, b: u128, negative: bool, mode: Rounding) -> Option<u128> {
    round_parts(a / b, a % b, b, negative, mode)
}

/// Combine the integer remainder comparison with any lower discarded
/// fraction. For an even divisor, only an exact midpoint can change sides.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    ensures ({
        let (lost, side) = result;
        (lost == (nonzero || tail))
        && ((side == Ordering::Less) == (half == Ordering::Less))
        && ((side == Ordering::Equal) == (half == Ordering::Equal && !tail))
        && ((side == Ordering::Greater) ==
            (half == Ordering::Greater || (half == Ordering::Equal && tail)))
    }),
))]
pub(crate) const fn with_tail(nonzero: bool, half: Ordering, tail: bool) -> (bool, Ordering) {
    let side = if tail && matches!(half, Ordering::Equal) {
        Ordering::Greater
    } else {
        half
    };
    (nonzero || tail, side)
}

/// Discard a block of decimal digits. A positive fraction below the
/// least digit can break a tie but cannot bridge a gap of one whole unit.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(result =>
    requires d > 0, d % 2 == 0,
    ensures ({
        let (q, lost, side) = result;
        let r = (m as int) % (d as int);
        q as int == (m as int) / (d as int)
        && (lost == (r != 0 || tail))
        && ((side == Ordering::Less) == (2*r < d as int))
        && ((side == Ordering::Equal) == (2*r == d as int && !tail))
        && ((side == Ordering::Greater) ==
            (2*r > d as int || (2*r == d as int && tail)))
    }),
))]
pub(crate) const fn cut_compact(m: u128, d: u128, tail: bool) -> (u128, bool, Ordering) {
    let r = m % d;
    let (lost, side) = with_tail(r != 0, compare_half(r, d), tail);
    (m / d, lost, side)
}

/// The largest exponent needed for a u128 coefficient is 38.
#[inline]
#[cfg_attr(verus_keep_ghost, verus_spec(d =>
    requires n <= 38,
    ensures d as int == vstd::arithmetic::power::pow(10, n as vstd::prelude::nat),
            d > 0, n > 0 ==> d >= 10,
))]
pub(crate) const fn power_of_ten(n: u32) -> u128 {
    #[cfg(verus_keep_ghost)]
    vstd::prelude::proof! { crate::contract::power_bound(n as vstd::prelude::nat); }
    match 10u128.checked_pow(n) {
        Some(d) => d,
        None => 0,
    }
}
