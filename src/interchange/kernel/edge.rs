//! Results next to the exponent limits and invalid operations of finite
//! numbers, which the common paths of the kernel decline.
//!
//! Each function answers all operands. It repeats the exact arithmetic of the
//! common path and leaves the rounding to [`finish::round`], which covers
//! every exponent. An infinity or a NaN goes on to [`special`].

use super::{
    Exact, Finite, Layout, Rounding, Status, Tagged, Truncated, decode, encode, exact, infinity,
    is_zero, moved, reduced, special, strip, sub, total, truncated, word,
};
use crate::{
    interchange::finish::{self, Unrounded},
    limbs::{double, scale},
};

/// Round an exact magnitude with any exponent and encode it.
///
/// If digits were cut from the magnitude before, its last digit is neither 0
/// nor 5, and rounding drops at least that digit.
#[inline(never)]
const fn round<T: Layout<N>, const N: usize>(
    x: Exact<N>,
    r: Rounding,
    dpd: bool,
) -> ([u64; N], Status) {
    let (neg, m, e) = (x.neg, x.m, x.exp - T::BIAS);
    let tail = false;
    let (z, flags) = finish::round::<T, T, N, N>(Unrounded { neg, m, e, tail }, r);
    if z.infinite {
        return (infinity::<T, N>(neg), flags);
    }
    let z = Finite {
        neg,
        exp: z.e + T::BIAS,
        coeff: z.coeff,
    };
    (encode::<T, N>(z, dpd), flags)
}

/// A number of at most P digits as an exact magnitude.
const fn widened<const N: usize>(x: Finite<N>) -> Exact<N> {
    Exact {
        neg: x.neg,
        exp: x.exp,
        m: (x.coeff, [0; N]),
    }
}

/// Compute a × b.
#[inline(never)]
pub(in crate::interchange) const fn product<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
    r: Rounding,
) -> ([u64; N], Status) {
    match exact::<T, N>(a, b) {
        Some(x) => round::<T, N>(x, r, a.1),
        None => special::product::<T, N>(a, b),
    }
}

/// Compute a × b + c.
#[inline(never)]
pub(in crate::interchange) const fn fused<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
    c: Tagged<N>,
    r: Rounding,
) -> ([u64; N], Status) {
    let (Some(x), Some(y)) = (exact::<T, N>(a, b), decode::<T, N>(c)) else {
        return special::fused::<T, N>(a, b, c);
    };
    let z = total::<T, N>(x, widened(y), T::P as i64, r);
    round::<T, N>(z, r, a.1)
}

/// Compute a × b + c × d or a × b - c × d.
#[inline(never)]
pub(in crate::interchange) const fn products<T: Layout<N>, const N: usize>(
    args: [Tagged<N>; 4],
    subtract: bool,
    r: Rounding,
) -> ([u64; N], Status) {
    let [a, b, c, d] = args;
    let (Some(x), Some(mut y)) = (exact::<T, N>(a, b), exact::<T, N>(c, d)) else {
        return special::products::<T, N>(args, subtract);
    };
    y.neg ^= subtract;
    let z = total::<T, N>(x, y, 2 * T::P as i64, r);
    round::<T, N>(z, r, a.1)
}

/// Compute a / b.
#[inline(never)]
pub(in crate::interchange) const fn quotient<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
    r: Rounding,
) -> ([u64; N], Status) {
    let dpd = a.1;
    let (Some(mut a), Some(b)) = (decode::<T, N>(a), decode::<T, N>(b)) else {
        return special::quotient::<T, N>(a, b);
    };
    a.neg = a.neg != b.neg;
    a.exp = a.exp - b.exp + T::BIAS;
    if is_zero(&b.coeff) {
        if is_zero(&a.coeff) {
            return special::invalid::<T, N>(Status::DIVISION_UNDEFINED);
        }
        return (infinity::<T, N>(a.neg), Status::DIVISION_BY_ZERO);
    }
    if is_zero(&a.coeff) {
        return round::<T, N>(widened(a), r, dpd);
    }
    let Truncated {
        mut exp,
        mut coeff,
        rem,
        divisor,
        places,
    } = truncated::<T, N>(a.coeff, b.coeff, a.exp);
    let mut high = 0;
    if is_zero(&rem) {
        let (q, zeros) = strip::<T, N>(coeff, places);
        (coeff, exp) = (q, exp + zeros);
    } else {
        // One more digit of 1, 5 or 9 tells whether the remainder is below
        // half of the divisor, half of it or above. Rounding always drops it.
        let (twice, carry) = double(rem, false);
        let (gap, below) = sub(twice, divisor, false);
        let digit = if carry || !below && !is_zero(&gap) {
            9
        } else if below {
            1
        } else {
            5
        };
        (coeff, high) = scale(coeff, 10, digit);
        exp -= 1;
    }
    let z = Exact {
        neg: a.neg,
        exp,
        m: (coeff, word(high)),
    };
    round::<T, N>(z, r, dpd)
}

/// Remainder of truncating division. The rounding mode changes nothing.
#[inline(never)]
pub(in crate::interchange) const fn remainder<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
    r: Rounding,
) -> ([u64; N], Status) {
    let dpd = a.1;
    let x = match (decode::<T, N>(a), decode::<T, N>(b)) {
        (Some(a), Some(b)) if is_zero(&b.coeff) => {
            return special::invalid::<T, N>(if is_zero(&a.coeff) {
                Status::DIVISION_UNDEFINED
            } else {
                Status::EMPTY
            });
        }
        (Some(a), Some(b)) => match reduced::<T, N>(a, b) {
            Some(x) => x,
            None => return special::invalid::<T, N>(Status::DIVISION_IMPOSSIBLE),
        },
        // Every number is smaller than an infinity.
        (Some(a), None) if special::is_infinite::<T, N>(&b) => a,
        _ => return special::remainder::<T, N>(a, b),
    };
    round::<T, N>(widened(x), r, dpd)
}

/// Multiply by a power of ten.
#[inline(never)]
pub(in crate::interchange) const fn scaled<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    power: i64,
    r: Rounding,
) -> ([u64; N], Status) {
    let Some(mut x) = decode::<T, N>(a) else {
        return special::unchanged::<T, N>(a);
    };
    x.exp += power;
    round::<T, N>(widened(x), r, a.1)
}

/// Round to a number of fractional places. The exponent can exceed the
/// largest one of the format up to Emax. A subnormal result raises Subnormal
/// but never Underflow.
#[inline(never)]
pub(in crate::interchange) const fn quantize<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    places: i64,
    r: Rounding,
) -> ([u64; N], Status) {
    let Some(x) = decode::<T, N>(a) else {
        return special::quantize::<T, N>(a);
    };
    let exp = T::BIAS.saturating_sub(places);
    if exp >= 0
        && exp <= T::BIAS + T::EMAX
        && let Some((x, before)) = moved::<T, N>(x, exp, r)
    {
        // The second step only appends zeros, unless it overflows.
        let (z, flags) = round::<T, N>(widened(x), r, a.1);
        if !flags.contains(Status::OVERFLOW) {
            return (z, Status(before.0 | flags.0));
        }
    }
    special::invalid::<T, N>(Status::EMPTY)
}
