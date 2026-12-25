//! Adjacent numbers of every interchange width in both encodings.
//!
//! The numbers of a format are the multiples of 10^e below 10^(P + e), for
//! every exponent e from Etiny to Etop. In its longest form a nonzero number
//! has P digits or the exponent Etiny. Both neighbors are then one unit away.
//! Below 10^(P - 1) the unit is a tenth, except at Etiny.
//!
//! No operation here raises a condition. Every function is
//! constant-evaluable. Inlining is forced only with optimization, as in
//! [`limbs`].
//!
//! [`limbs`]: crate::limbs

use super::{
    codec::{Finite, Tagged, class, decode, encode, infinity, pack, payload},
    kernel::Layout,
};
use crate::{
    Kind,
    limbs::{add, append, digits, is_zero, sub, word},
};

/// The next number toward an infinity, whose sign is given. Return that
/// infinity unchanged and quiet a NaN.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn next<T: Layout<N>, const N: usize>(a: Tagged<N>, down: bool) -> [u64; N] {
    match decode::<T, N>(a) {
        Some(x) => step::<T, N>(extend::<T, N>(x), down, a.1),
        None => special::<T, N>(a, down),
    }
}

/// The next number toward another, in the encoding of the first operand. An
/// equal number gives its sign, and the exponent stays. The first of two NaNs
/// decides, but a signaling one precedes a quiet one.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn toward<T: Layout<N>, const N: usize>(a: Tagged<N>, b: Tagged<N>) -> [u64; N] {
    let Some(x) = decode::<T, N>(a) else {
        return toward_special::<T, N>(a, b);
    };
    let Some(y) = decode::<T, N>(b) else {
        return toward_special::<T, N>(a, b);
    };
    let equal = Finite { neg: y.neg, ..x };
    let u = extend::<T, N>(x);
    let down = if x.neg == y.neg {
        // The longest forms are ordered by their exponents first.
        let v = extend::<T, N>(y);
        if u.exp == v.exp {
            let (gap, below) = sub(u.coeff, v.coeff, false);
            if is_zero(&gap) {
                return encode::<T, N>(equal, a.1);
            }
            below == x.neg
        } else {
            (u.exp < v.exp) == x.neg
        }
    } else if is_zero(&x.coeff) && is_zero(&y.coeff) {
        return encode::<T, N>(equal, a.1);
    } else {
        y.neg
    };
    step::<T, N>(u, down, a.1)
}

/// The neighbor of a finite number in its longest form.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn step<T: Layout<N>, const N: usize>(x: Finite<N>, down: bool, dpd: bool) -> [u64; N] {
    let (Finite { neg, exp, coeff }, one) = (x, word(1));
    let z = if is_zero(&coeff) {
        // Both zeros are next to the two least magnitudes.
        Finite {
            neg: down,
            exp: 0,
            coeff: one,
        }
    } else if neg == down {
        let coeff = add(coeff, one, false).0;
        if sub(coeff, T::LIMIT, false).1 {
            Finite { neg, exp, coeff }
        } else if exp == T::TOP {
            return infinity::<T, N>(neg);
        } else {
            Finite {
                neg,
                exp: exp + 1,
                coeff: T::DECADE,
            }
        }
    } else {
        let coeff = sub(coeff, one, false).0;
        if exp > 0 && sub(coeff, T::DECADE, false).1 {
            Finite {
                neg,
                exp: exp - 1,
                coeff: sub(T::LIMIT, one, false).0,
            }
        } else {
            Finite { neg, exp, coeff }
        }
    };
    encode::<T, N>(z, dpd)
}

/// The longest form of a finite number: append zeros, up to P digits or
/// Etiny. Every zero gets the exponent Etiny.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn extend<T: Layout<N>, const N: usize>(x: Finite<N>) -> Finite<N> {
    if x.exp == 0 || !sub(x.coeff, T::DECADE, false).1 {
        return x;
    }
    if is_zero(&x.coeff) {
        return Finite { exp: 0, ..x };
    }
    let room = (T::P - digits((x.coeff, [0; N]), T::TEN)) as i64;
    let places = if room < x.exp { room } else { x.exp };
    Finite {
        // At most P digits, which fit N limbs.
        coeff: append(x.coeff, places, T::TEN).0,
        exp: x.exp - places,
        ..x
    }
}

/// The neighbor of an infinity or a NaN.
#[cold]
#[inline(never)]
const fn special<T: Layout<N>, const N: usize>(a: Tagged<N>, down: bool) -> [u64; N] {
    let (neg, kind) = class::<T, N>(&a.0);
    if !matches!(kind, Kind::Infinite) {
        return quiet::<T, N>(a, a.1);
    }
    if neg == down {
        return infinity::<T, N>(neg);
    }
    // Write a whole constant with wide stores. Callers that load the result
    // as vectors would have to wait for single limbs.
    match (neg, a.1) {
        (false, false) => const { largest::<T, N>(false, false) },
        (true, false) => const { largest::<T, N>(true, false) },
        (false, true) => const { largest::<T, N>(false, true) },
        (true, true) => const { largest::<T, N>(true, true) },
    }
}

/// The finite number with the largest magnitude.
const fn largest<T: Layout<N>, const N: usize>(neg: bool, dpd: bool) -> [u64; N] {
    let x = Finite {
        neg,
        exp: T::TOP,
        coeff: sub(T::LIMIT, word(1), false).0,
    };
    encode::<T, N>(x, dpd)
}

/// The neighbor toward another number, where at least one of the two is an
/// infinity or a NaN.
#[cold]
#[inline(never)]
const fn toward_special<T: Layout<N>, const N: usize>(a: Tagged<N>, b: Tagged<N>) -> [u64; N] {
    let ((x, first), (y, second)) = (class::<T, N>(&a.0), class::<T, N>(&b.0));
    match (first, second) {
        (Kind::Signaling, _) => quiet::<T, N>(a, a.1),
        (_, Kind::Signaling) => quiet::<T, N>(b, a.1),
        (Kind::Quiet, _) => quiet::<T, N>(a, a.1),
        (_, Kind::Quiet) => quiet::<T, N>(b, a.1),
        // Equal infinities stay.
        (_, Kind::Infinite) => next::<T, N>(a, y),
        _ => special::<T, N>(a, !x),
    }
}

/// Quiet a NaN, keeping its sign and its payload.
const fn quiet<T: Layout<N>, const N: usize>(a: Tagged<N>, dpd: bool) -> [u64; N] {
    let x = Finite {
        neg: class::<T, N>(&a.0).0,
        exp: 0,
        coeff: payload::<T, N>(a),
    };
    pack::<T, N>(x, Kind::Quiet, dpd)
}
