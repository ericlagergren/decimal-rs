//! Infinities, NaNs and invalid operations.
//!
//! At least one operand of each operation is an infinity or a NaN. Where the
//! standards leave a choice:
//! - the first signaling NaN precedes the first quiet one,
//! - a NaN keeps its sign and its payload, also in a subtraction,
//! - zero times infinity is invalid even beside a NaN.

use core::cmp::Ordering;

use super::{Layout, Status};
use crate::{
    Kind,
    interchange::codec::{Finite, Tagged, class, decode, encode, infinity, nan, pack, payload},
    limbs::{is_zero, sub},
};

/// The result of an invalid operation, which can raise more conditions.
#[inline(never)]
pub(in crate::interchange) const fn invalid<T: Layout<N>, const N: usize>(
    more: Status,
) -> ([u64; N], Status) {
    (nan::<T, N>(), Status(Status::INVALID_OPERATION.0 | more.0))
}

/// The NaN that decides the result, and the condition that it raises.
const fn deciding<T: Layout<N>, const N: usize>(args: &[Tagged<N>]) -> Option<(Tagged<N>, Status)> {
    let (mut quiet, mut rest) = (None, args);
    while let [x, more @ ..] = rest {
        match class::<T, N>(&x.0).1 {
            Kind::Signaling => return Some((*x, Status::INVALID_OPERATION)),
            Kind::Quiet if quiet.is_none() => quiet = Some((*x, Status::EMPTY)),
            _ => {}
        }
        rest = more;
    }
    quiet
}

/// The quiet result of an operation on a NaN.
const fn diagnostic<T: Layout<N>, const N: usize>(
    args: &[Tagged<N>],
    dpd: bool,
) -> Option<([u64; N], Status)> {
    let Some((x, flags)) = deciding::<T, N>(args) else {
        return None;
    };
    let x = Finite {
        neg: class::<T, N>(&x.0).0,
        exp: 0,
        coeff: payload::<T, N>(x),
    };
    Some((pack::<T, N>(x, Kind::Quiet, dpd), flags))
}

/// The sign of an infinity.
const fn infinite<T: Layout<N>, const N: usize>(a: &Tagged<N>) -> Option<bool> {
    match class::<T, N>(&a.0) {
        (neg, Kind::Infinite) => Some(neg),
        _ => None,
    }
}

/// Whether an operand is an infinity.
pub(super) const fn is_infinite<T: Layout<N>, const N: usize>(a: &Tagged<N>) -> bool {
    infinite::<T, N>(a).is_some()
}

/// Whether an operand is a zero.
const fn zero<T: Layout<N>, const N: usize>(a: &Tagged<N>) -> bool {
    match decode::<T, N>(*a) {
        Some(x) => is_zero(&x.coeff),
        None => false,
    }
}

/// Whether a zero meets an infinity.
const fn undefined<T: Layout<N>, const N: usize>(a: &Tagged<N>, b: &Tagged<N>) -> bool {
    is_infinite::<T, N>(a) && zero::<T, N>(b) || is_infinite::<T, N>(b) && zero::<T, N>(a)
}

/// The sign of a product if it is infinite. Neither operand is a NaN.
const fn infinite_product<T: Layout<N>, const N: usize>(
    a: &Tagged<N>,
    b: &Tagged<N>,
) -> Option<bool> {
    if is_infinite::<T, N>(a) || is_infinite::<T, N>(b) {
        Some(class::<T, N>(&a.0).0 != class::<T, N>(&b.0).0)
    } else {
        None
    }
}

/// Add two terms, given the signs of those that are infinite. At least one is.
const fn added<T: Layout<N>, const N: usize>(
    a: Option<bool>,
    b: Option<bool>,
    subtract: bool,
) -> ([u64; N], Status) {
    debug_assert!(a.is_some() || b.is_some());
    let neg = match (a, b) {
        (Some(a), Some(b)) if a != (b != subtract) => return invalid::<T, N>(Status::EMPTY),
        (Some(neg), _) => neg,
        (None, b) => matches!(b, Some(b) if b != subtract),
    };
    (infinity::<T, N>(neg), Status::EMPTY)
}

/// Compute a + b or a - b.
#[inline(never)]
pub(in crate::interchange) const fn sum<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
    subtract: bool,
) -> ([u64; N], Status) {
    if let Some(z) = diagnostic::<T, N>(&[a, b], a.1) {
        return z;
    }
    added::<T, N>(infinite::<T, N>(&a), infinite::<T, N>(&b), subtract)
}

/// Compute a × b.
#[inline(never)]
pub(in crate::interchange) const fn product<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
) -> ([u64; N], Status) {
    if undefined::<T, N>(&a, &b) {
        return invalid::<T, N>(Status::EMPTY);
    }
    if let Some(z) = diagnostic::<T, N>(&[a, b], a.1) {
        return z;
    }
    added::<T, N>(infinite_product::<T, N>(&a, &b), None, false)
}

/// Compute a × b + c.
#[inline(never)]
pub(in crate::interchange) const fn fused<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
    c: Tagged<N>,
) -> ([u64; N], Status) {
    if undefined::<T, N>(&a, &b) {
        return invalid::<T, N>(Status::EMPTY);
    }
    if let Some(z) = diagnostic::<T, N>(&[a, b, c], a.1) {
        return z;
    }
    added::<T, N>(
        infinite_product::<T, N>(&a, &b),
        infinite::<T, N>(&c),
        false,
    )
}

/// Compute a × b + c × d or a × b - c × d.
#[inline(never)]
pub(in crate::interchange) const fn products<T: Layout<N>, const N: usize>(
    args: [Tagged<N>; 4],
    subtract: bool,
) -> ([u64; N], Status) {
    let [a, b, c, d] = &args;
    if undefined::<T, N>(a, b) || undefined::<T, N>(c, d) {
        return invalid::<T, N>(Status::EMPTY);
    }
    if let Some(z) = diagnostic::<T, N>(&args, a.1) {
        return z;
    }
    added::<T, N>(
        infinite_product::<T, N>(a, b),
        infinite_product::<T, N>(c, d),
        subtract,
    )
}

/// Compute a / b.
#[inline(never)]
pub(in crate::interchange) const fn quotient<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
) -> ([u64; N], Status) {
    if let Some(z) = diagnostic::<T, N>(&[a, b], a.1) {
        return z;
    }
    let neg = class::<T, N>(&a.0).0 != class::<T, N>(&b.0).0;
    match (infinite::<T, N>(&a), infinite::<T, N>(&b)) {
        (Some(_), Some(_)) => invalid::<T, N>(Status::EMPTY),
        (Some(_), None) => (infinity::<T, N>(neg), Status::EMPTY),
        // The smallest exponent takes the place of one below every other.
        (None, _) => {
            let x = Finite {
                neg,
                exp: 0,
                coeff: [0; N],
            };
            (encode::<T, N>(x, a.1), Status::CLAMPED)
        }
    }
}

/// Remainder of a / b, unless it is a finite number divided by an infinity.
#[inline(never)]
pub(in crate::interchange) const fn remainder<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
) -> ([u64; N], Status) {
    match diagnostic::<T, N>(&[a, b], a.1) {
        Some(z) => z,
        None => invalid::<T, N>(Status::EMPTY),
    }
}

/// Square root, also of a negative number.
#[inline(never)]
pub(in crate::interchange) const fn sqrt<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
) -> ([u64; N], Status) {
    match class::<T, N>(&a.0) {
        (true, Kind::Finite | Kind::Infinite) => invalid::<T, N>(Status::EMPTY),
        _ => unchanged::<T, N>(a),
    }
}

/// An operation that keeps an infinity.
#[inline(never)]
pub(in crate::interchange) const fn unchanged<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
) -> ([u64; N], Status) {
    match diagnostic::<T, N>(&[a], a.1) {
        Some(z) => z,
        None => (infinity::<T, N>(class::<T, N>(&a.0).0), Status::EMPTY),
    }
}

/// Set the exponent, which an infinity does not have.
#[inline(never)]
pub(in crate::interchange) const fn quantize<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
) -> ([u64; N], Status) {
    match diagnostic::<T, N>(&[a], a.1) {
        Some(z) => z,
        None => invalid::<T, N>(Status::EMPTY),
    }
}

/// Order of two integers.
const fn order(a: i8, b: i8) -> Ordering {
    if a < b {
        Ordering::Less
    } else if a > b {
        Ordering::Greater
    } else {
        Ordering::Equal
    }
}

/// Place an infinity below or above every finite number.
const fn side(infinite: Option<bool>) -> i8 {
    match infinite {
        Some(true) => -1,
        None => 0,
        Some(false) => 1,
    }
}

/// Numerical order, or None beside a NaN.
#[inline(never)]
pub(in crate::interchange) const fn compare<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
) -> Option<Ordering> {
    if deciding::<T, N>(&[a, b]).is_some() {
        return None;
    }
    Some(order(
        side(infinite::<T, N>(&a)),
        side(infinite::<T, N>(&b)),
    ))
}

/// Numerical order of a × b and c × d, or None if either has no value.
#[inline(never)]
pub(in crate::interchange) const fn compare_products<T: Layout<N>, const N: usize>(
    args: [Tagged<N>; 4],
) -> Option<Ordering> {
    let [a, b, c, d] = &args;
    if deciding::<T, N>(&args).is_some() || undefined::<T, N>(a, b) || undefined::<T, N>(c, d) {
        return None;
    }
    Some(order(
        side(infinite_product::<T, N>(a, b)),
        side(infinite_product::<T, N>(c, d)),
    ))
}

/// Total order of the representations. Signaling NaNs follow infinity and
/// precede quiet ones. The payload orders NaNs of the same kind. Negative
/// words are in the reverse order.
#[inline(never)]
pub(in crate::interchange) const fn total_order<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
) -> Ordering {
    /// Position among the kinds of positive words.
    const fn rank(kind: Kind) -> i8 {
        match kind {
            Kind::Finite => 0,
            Kind::Infinite => 1,
            Kind::Signaling => 2,
            Kind::Quiet => 3,
        }
    }
    let ((m, k), (n, l)) = (class::<T, N>(&a.0), class::<T, N>(&b.0));
    if m != n {
        return if m { Ordering::Less } else { Ordering::Greater };
    }
    let mut z = order(rank(k), rank(l));
    if matches!((z, k), (Ordering::Equal, Kind::Signaling | Kind::Quiet)) {
        let (gap, below) = sub(payload::<T, N>(a), payload::<T, N>(b), false);
        z = if below {
            Ordering::Less
        } else if is_zero(&gap) {
            Ordering::Equal
        } else {
            Ordering::Greater
        };
    }
    if m { z.reverse() } else { z }
}
