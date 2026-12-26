//! Finite arithmetic for every interchange width and both encodings.
//!
//! IEEE 754 derives the precision, the exponent range and all field widths
//! from the storage size K. A [`Layout`] adds the powers of ten that fit the
//! limb count N. Every function is constant-evaluable, so that the `const_`
//! methods and the runtime methods share one path.
//!
//! None stands for a nonfinite operand or for a result next to the exponent
//! limits. The callers then use [`edge`] or, if only a nonfinite operand can be
//! the reason, [`special`]. They call it through one cold function per
//! operation with their own arguments, so that the common path needs no stack
//! frame for that call.
//!
//! Inlining is forced only with optimization, as in [`limbs`].
#![expect(
    clippy::indexing_slicing,
    reason = "each table index is bounded by the precision, as documented at its use"
)]

use core::cmp::Ordering;

use super::codec::{Finite, Tagged, decode, encode, infinity};
use crate::{
    Rounding, Status,
    limbs::{
        self, Limits, Pair, Rounded, accumulate, add, digits, increments, is_zero, mul_wide,
        nearest, scale, split, split_far, sub, word,
    },
};

pub(super) mod edge;
mod layout;
pub(super) mod special;
#[cfg(test)]
use layout::layouts;
pub(super) use layout::{K32, K64, K96, K128, K256, Layout};

/// Every layout in the form that [`limbs::round`] takes.
trait Limited<const N: usize>: Layout<N> {
    /// The parameters and tables for [`limbs::round`].
    const LIMITS: Limits<'static, N> = {
        // The proofs of the limb kernel require these bounds.
        assert!(Self::P > 0 && Self::P + Self::CUT.len() <= Self::TEN.len());
        assert!(Self::P + 3 <= Self::CUT.len());
        Limits {
            p: Self::P,
            top: Self::TOP,
            ten: Self::TEN,
            cut: Self::CUT,
            limit: Self::LIMIT,
            decade: Self::DECADE,
        }
    };
}
impl<T: Layout<N>, const N: usize> Limited<N> for T {}

/// Tables of the 256-bit formats, for other types with coefficients of at
/// most 70 digits.
#[cfg(feature = "alloc")]
pub(crate) mod quad {
    use super::{K256, Layout, Pair};
    use crate::{
        Rounding,
        limbs::{Far, Reciprocal},
    };

    /// Powers of ten through 10^143.
    pub(crate) const TEN: &[Pair<4>] = <K256 as Layout<4>>::TEN;
    /// Reciprocals for cuts of at most 72 digits.
    pub(crate) const CUT: &[Reciprocal<4>] = <K256 as Layout<4>>::CUT;
    /// Reciprocals for cuts from [`FIRST`] to 139 digits.
    pub(crate) const FAR: &[Far<4>] = <K256 as Layout<4>>::FAR;
    /// Smallest cut in [`FAR`].
    pub(crate) const FIRST: usize = <K256 as Layout<4>>::FIRST;

    /// Whether an inexact quotient rounds away from zero. The discarded part
    /// is below half a unit, half a unit or above it.
    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(crate) const fn increments(
        neg: bool,
        q: &[u64; 4],
        below: bool,
        tie: bool,
        r: Rounding,
    ) -> bool {
        super::increments(neg, q, below, tie, r)
    }
}

/// Tables of the 128-bit formats.
#[cfg(feature = "alloc")]
pub(crate) mod double {
    use super::{K128, Layout, Pair};
    use crate::limbs::Reciprocal;
    /// Powers of ten.
    pub(crate) const TEN: &[Pair<2>] = <K128 as Layout<2>>::TEN;
    /// Reciprocals for cuts of at most 36 digits.
    pub(crate) const CUT: &[Reciprocal<2>] = <K128 as Layout<2>>::CUT;
}

/// The exact rounded exponent exceeds the highest representable quantum.
#[cold]
const fn overflow<T: Layout<N>, const N: usize>(
    neg: bool,
    r: Rounding,
    dpd: bool,
) -> ([u64; N], Status) {
    let z = if r.increment(neg, 9, Ordering::Greater) {
        infinity::<T, N>(neg)
    } else {
        let coeff = sub(T::LIMIT, word(1), false).0;
        encode::<T, N>(
            Finite {
                neg,
                exp: T::TOP,
                coeff,
            },
            dpd,
        )
    };
    (
        z,
        Status(Status::OVERFLOW.0 | Status::INEXACT.0 | Status::ROUNDED.0),
    )
}

/// Round an exact magnitude of at most 2 P + 2 digits and encode it.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn round<T: Layout<N>, const N: usize>(
    neg: bool,
    m: Pair<N>,
    exp: i64,
    r: Rounding,
    dpd: bool,
) -> Option<([u64; N], Status)> {
    finish::<T, N>(neg, limbs::round(neg, m, exp, r, &T::LIMITS), r, dpd)
}

/// Encode a rounded number.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn finish<T: Layout<N>, const N: usize>(
    neg: bool,
    z: Option<Rounded<N>>,
    r: Rounding,
    dpd: bool,
) -> Option<([u64; N], Status)> {
    let Some(z) = z else {
        return None;
    };
    if z.over {
        return Some(overflow::<T, N>(neg, r, dpd));
    }
    let x = Finite {
        neg,
        exp: z.exp,
        coeff: z.coeff,
    };
    // A branch of its own for exact results keeps the encoding of each case
    // apart, which is faster.
    if z.flags.0 & Status::ROUNDED.0 == 0 {
        return Some((encode::<T, N>(x, dpd), z.flags));
    }
    Some((encode::<T, N>(x, dpd), z.flags))
}

/// Append at most P + 1 zeros.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn shift<T: Layout<N>, const N: usize>(coeff: [u64; N], places: i64) -> Pair<N> {
    limbs::append(coeff, places, T::TEN)
}

/// Add or subtract, rounding once. The first operand selects the encoding.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn sum<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
    subtract: bool,
    r: Rounding,
) -> Option<([u64; N], Status)> {
    let dpd = a.1;
    let (Some(a), Some(b)) = (decode::<T, N>(a), decode::<T, N>(b)) else {
        return None;
    };
    let y = (b.neg != subtract, b.coeff, b.exp);
    let (neg, z) = limbs::sum((a.neg, a.coeff, a.exp), y, r, &T::LIMITS);
    finish::<T, N>(neg, z, r, dpd)
}

/// Multiply, rounding once. The first operand selects the encoding.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn product<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
    r: Rounding,
) -> Option<([u64; N], Status)> {
    let dpd = a.1;
    let Some(a) = decode::<T, N>(a) else {
        return None;
    };
    let Some(b) = decode::<T, N>(b) else {
        return None;
    };
    let exp = a.exp + b.exp - T::BIAS;
    if exp < 0 {
        return None;
    }
    let neg = a.neg != b.neg;
    // Two one-word coefficients have an exact two-word product. Avoid
    // widening it again if neither rounding nor subnormal flags are needed.
    if N > 1 && limbs::is_word(&a.coeff) && limbs::is_word(&b.coeff) {
        let coeff = limbs::unpair(a.coeff[0] as u128 * b.coeff[0] as u128);
        if exp >= T::P as i64 - 1 && exp <= T::TOP && sub(coeff, T::LIMIT, false).1 {
            let z = Finite { neg, exp, coeff };
            return Some((encode::<T, N>(z, dpd), Status::EMPTY));
        }
    }
    let z = limbs::multiply(neg, a.coeff, b.coeff, exp, r, &T::LIMITS);
    finish::<T, N>(neg, z, r, dpd)
}

/// An unrounded finite number of at most 2 P digits.
#[derive(Clone, Copy)]
struct Exact<const N: usize> {
    /// Sign, including on zeros.
    neg: bool,
    /// Exponent above Etiny, which can be outside the format's range.
    exp: i64,
    /// Magnitude.
    m: Pair<N>,
}

/// Decode two operands and multiply them exactly.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn exact<T: Layout<N>, const N: usize>(a: Tagged<N>, b: Tagged<N>) -> Option<Exact<N>> {
    let Some(a) = decode::<T, N>(a) else {
        return None;
    };
    let Some(b) = decode::<T, N>(b) else {
        return None;
    };
    Some(Exact {
        neg: a.neg != b.neg,
        exp: a.exp + b.exp - T::BIAS,
        m: limbs::mul(a.coeff, b.coeff),
    })
}

/// Append zeros to a result of at most 2 P + 1 digits.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn raise<T: Layout<N>, const N: usize>(m: Pair<N>, places: usize) -> Pair<N> {
    if N > 1 && places <= 19 {
        let (lo, c) = scale(m.0, limbs::TEN[places], 0);
        return (lo, scale(m.1, limbs::TEN[places], c).0);
    }
    // Either the coefficient or the power fits in N limbs.
    if is_zero(&m.1) {
        mul_wide(m.0, &T::TEN[places])
    } else {
        mul_wide(T::TEN[places].0, &m)
    }
}

/// Drop the last places of an exact number. A nonzero tail moves the last
/// digit off 0 and 5, as in [`limbs::sum`].
#[inline(never)]
const fn crop<T: Layout<N>, const N: usize>(y: Exact<N>, places: i64) -> Exact<N> {
    let (p, exp) = (T::P as i64, y.exp + places);
    let short = is_zero(&y.m.1) && sub(y.m.0, T::LIMIT, false).1;
    // Cutting at least P digits from a product of at most 2 P leaves
    // at most P. Use the narrower remainder while the divisor fits.
    let (m, exact) = if (short || places >= p) && places < T::CUT.len() as i64 {
        let (q, rem) = split(y.m, &T::CUT[places as usize]);
        ((q, [0; N]), is_zero(&rem))
    } else if short || places >= 2 * p {
        (([0; N], [0; N]), is_zero(&y.m.0) && is_zero(&y.m.1))
    } else if places > p {
        let k = places as usize;
        let (q, rem) = split_far(y.m, &T::FAR[k - T::FIRST], &T::TEN[k]);
        ((q, [0; N]), is_zero(&rem.0) && is_zero(&rem.1))
    } else {
        // Cut the lower P digits, then append the rest above them.
        let (high, low) = split(y.m, &T::CUT[T::P]);
        let (q, rem) = split((low, [0; N]), &T::CUT[places as usize]);
        let m = shift::<T, N>(high, p - places);
        // The sum stays below 10^(2 P), so that the high half has room.
        let (lo, c) = add(m.0, q, false);
        ((lo, add(m.1, [0; N], c).0), is_zero(&rem))
    };
    // Both halves count for the last digit, since 2^64 is one modulo five.
    let mut sticky = false;
    if !exact {
        let five = (limbs::last_digit(&m.0) % 5 + limbs::last_digit(&m.1) % 5) % 5;
        sticky = five == 0;
    }
    let (lo, c) = add(m.0, [0; N], sticky);
    let m = (lo, add(m.1, [0; N], c).0);
    Exact { m, exp, ..y }
}

/// Bring two exact numbers to the exponent of the second result, so that
/// their sum rounds like the exact one. The second operand has at most the
/// given number of digits.
///
/// If the operand with the larger exponent has more than 2 P + 1 digits
/// once aligned, it is at least ten times the other. The sum then has more
/// than P digits after it is cut to P + 2 or more, and the tail of the
/// smaller operand is below the last of them.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn aligned<T: Layout<N>, const N: usize>(
    a: Exact<N>,
    b: Exact<N>,
    b_digits: i64,
) -> (bool, Pair<N>, Exact<N>) {
    let p = T::P as i64;
    let (x, mut y) = if a.exp < b.exp {
        // A single addend shifted by at most P + 1 places fits without
        // counting digits. Its high half is zero.
        let gap = b.exp - a.exp;
        if b_digits == p && gap <= p + 1 {
            return (b.neg, shift::<T, N>(b.m.0, gap), a);
        }
        (b, a)
    } else {
        (a, b)
    };
    let mut gap = x.exp - y.exp;
    let mut m = x.m;
    if gap > 0 {
        if gap > 1 {
            let len = digits(m, T::TEN) as i64;
            if len + gap > 2 * p + 1 {
                let most = if len > p { 1 } else { p + 2 - len };
                // A zero is the same at every exponent and needs no
                // alignment.
                if len != 0 {
                    y = crop::<T, N>(y, gap - most);
                }
                gap = most;
            }
        }
        m = raise::<T, N>(m, gap as usize);
    }
    (x.neg, m, y)
}

/// Add two exact numbers as in [`aligned`] and round once.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn total<T: Layout<N>, const N: usize>(
    a: Exact<N>,
    b: Exact<N>,
    b_digits: i64,
    r: Rounding,
    dpd: bool,
) -> Option<([u64; N], Status)> {
    let (neg, m, y) = aligned::<T, N>(a, b, b_digits);
    // With like signs there is no cancellation or sign change.
    if N > 1 && neg == y.neg {
        let (lo, carry) = add(m.0, y.m.0, false);
        let hi = add(m.1, y.m.1, carry).0;
        return round::<T, N>(neg, (lo, hi), y.exp, r, dpd);
    }
    let (neg, z) = limbs::combine(neg, m, y.neg, y.m, y.exp, r, &T::LIMITS);
    finish::<T, N>(neg, z, r, dpd)
}

/// Compute a × b + c, rounding once. The first operand selects the
/// encoding.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn fused<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
    c: Tagged<N>,
    r: Rounding,
) -> Option<([u64; N], Status)> {
    let Some(m) = exact::<T, N>(a, b) else {
        return None;
    };
    let Some(c) = decode::<T, N>(c) else {
        return None;
    };
    let (p, gap) = (T::P as i64, c.exp - m.exp);
    if gap > p + 1 {
        let len = digits((c.coeff, [0; N]), T::TEN) as i64;
        if len != 0
            && len + gap > 2 * p + 1
            && let Some(z) = dominated::<T, N>(m, c, p - len, r, a.1)
        {
            return Some(z);
        }
    }
    let c = Exact {
        neg: c.neg,
        exp: c.exp,
        m: (c.coeff, [0; N]),
    };
    total::<T, N>(m, c, p, r, a.1)
}

/// Add an exact product to an addend whose P digits, once padded, end at
/// least P + 2 places above the end of the product. This is the usual step
/// of a running sum. Cut the product at the addend's quantum, so that the
/// remainder alone decides the rounding.
///
/// None also stands for a sum in another decade.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn dominated<T: Layout<N>, const N: usize>(
    x: Exact<N>,
    c: Finite<N>,
    pad: i64,
    r: Rounding,
    dpd: bool,
) -> Option<([u64; N], Status)> {
    let mut exp = c.exp - pad;
    if exp < 0 {
        return None;
    }
    let coeff = mul_wide(T::TEN[pad as usize].0, &(c.coeff, [0; N])).0;
    let places = exp - x.exp;
    let p = T::P as i64;
    // Without a table entry the product is below one unit. Beyond 2 P
    // places it is below a tenth, as it is with a larger divisor.
    let k = if places > 2 * p + 1 {
        2 * p + 1
    } else {
        places
    } as usize;
    let (q, rem) = if k < 2 * T::P {
        split_far(x.m, &T::FAR[k - T::FIRST], &T::TEN[k])
    } else {
        ([0; N], x.m)
    };
    let mut flags = Status::ROUNDED;
    let mut z = coeff;
    let minus = x.neg != c.neg;
    let exact = is_zero(&rem.0) && is_zero(&rem.1);
    if minus {
        // Borrow one unit for a nonzero fraction.
        z = sub(z, q, !exact).0;
    } else {
        z = add(z, q, false).0;
    }
    if !sub(z, T::LIMIT, false).1 || sub(z, T::DECADE, false).1 {
        return None;
    }
    if !exact {
        flags = Status(Status::ROUNDED.0 | Status::INEXACT.0);
        let (lo, carry) = limbs::double(rem.0, false);
        let twice = (lo, limbs::double(rem.1, carry).0);
        let (gap, below) = limbs::sub_pair(twice, &T::TEN[k]);
        let tie = is_zero(&gap.0) && is_zero(&gap.1);
        // The fraction is the complement after a borrow.
        let below = !tie && below != minus;
        z = add(z, [0; N], increments(c.neg, &z, below, tie, r)).0;
        if is_zero(&sub(z, T::LIMIT, false).0) {
            z = T::DECADE;
            exp += 1;
            if exp > T::TOP {
                return None;
            }
        }
    }
    let z = Finite {
        neg: c.neg,
        exp,
        coeff: z,
    };
    Some((encode::<T, N>(z, dpd), flags))
}

/// Compute a × b + c × d or a × b - c × d, rounding once. The first
/// operand selects the encoding.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn products<T: Layout<N>, const N: usize>(
    [a, b, c, d]: [Tagged<N>; 4],
    subtract: bool,
    r: Rounding,
) -> Option<([u64; N], Status)> {
    let Some(x) = exact::<T, N>(a, b) else {
        return None;
    };
    let Some(mut y) = exact::<T, N>(c, d) else {
        return None;
    };
    y.neg ^= subtract;
    total::<T, N>(x, y, 2 * T::P as i64, r, a.1)
}

/// Numerical order of a × b and c × d.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn compare_products<T: Layout<N>, const N: usize>(
    [a, b, c, d]: [Tagged<N>; 4],
) -> Option<Ordering> {
    let (Some(a), Some(b)) = (exact::<T, N>(a, b), exact::<T, N>(c, d)) else {
        return None;
    };
    let swap = a.exp < b.exp;
    let (x, y) = if swap { (b, a) } else { (a, b) };
    let (gap, len) = (x.exp - y.exp, digits(x.m, T::TEN) as i64);
    let m = if len == 0 {
        x.m
    } else if len + gap > 2 * T::P as i64 + 1 {
        // The other product is smaller whatever its sign.
        return Some(order(&x.m, x.neg == swap));
    } else {
        raise::<T, N>(x.m, gap as usize)
    };
    let (lo, hi, negative) = accumulate(m, y.m, x.neg == y.neg);
    Some(order(&(lo, hi), (x.neg != negative) == swap))
}

/// Order from the magnitude and the sign of a difference.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn order<const N: usize>(m: &Pair<N>, positive: bool) -> Ordering {
    if is_zero(&m.0) && is_zero(&m.1) {
        Ordering::Equal
    } else if positive {
        Ordering::Greater
    } else {
        Ordering::Less
    }
}

/// Bound an alignment for comparison. Any nonzero multiple of 10^P
/// exceeds every coefficient.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn places(gap: i64, most: i64) -> i64 {
    if gap < 0 {
        0
    } else if gap > most {
        most
    } else {
        gap
    }
}

/// Signed value of an aligned coefficient with a single limb.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn signed<const N: usize>((lo, hi): Pair<N>, neg: bool) -> i128 {
    let m = lo[0] as i128 | (hi[0] as i128) << 64;
    if neg { -m } else { m }
}

/// Numerical order. Zeros are equal whatever their sign and exponent.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn compare<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
) -> Option<Ordering> {
    let (Some(a), Some(b)) = (decode::<T, N>(a), decode::<T, N>(b)) else {
        return None;
    };
    let most = T::P as i64;
    if N == 1 {
        // Signed words need no branch on the signs or the exponents.
        let x = signed(shift::<T, N>(a.coeff, places(a.exp - b.exp, most)), a.neg);
        let y = signed(shift::<T, N>(b.coeff, places(b.exp - a.exp, most)), b.neg);
        return Some(if x < y {
            Ordering::Less
        } else if x > y {
            Ordering::Greater
        } else {
            Ordering::Equal
        });
    }
    if a.exp == b.exp && a.neg == b.neg {
        let (gap, below) = sub(a.coeff, b.coeff, false);
        return Some(if is_zero(&gap) {
            Ordering::Equal
        } else if below == a.neg {
            Ordering::Greater
        } else {
            Ordering::Less
        });
    }
    let swap = a.exp < b.exp;
    let (x, y) = if swap { (b, a) } else { (a, b) };
    let m = shift::<T, N>(x.coeff, places(x.exp - y.exp, most));
    // Subtract signed values, so that the signs need no branch.
    let (lo, hi, negative) = accumulate(m, (y.coeff, [0; N]), x.neg == y.neg);
    Some(order(&(lo, hi), (x.neg != negative) == swap))
}

/// Total order of the representations. Negative numbers precede positive
/// ones, zeros included. Equal magnitudes are ordered by their exponents.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn total_order<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
) -> Option<Ordering> {
    let (Some(a), Some(b)) = (decode::<T, N>(a), decode::<T, N>(b)) else {
        return None;
    };
    let most = T::P as i64;
    if N == 1 {
        // The exponent breaks ties below the aligned coefficient. Adding one
        // keeps the sign of a zero.
        const { assert!(N > 1 || T::TOP < 1 << 10) };
        let x = signed(shift::<T, N>(a.coeff, places(a.exp - b.exp, most)), false);
        let y = signed(shift::<T, N>(b.coeff, places(b.exp - a.exp, most)), false);
        let (x, y) = (x << 11 | (a.exp + 1) as i128, y << 11 | (b.exp + 1) as i128);
        let (x, y) = (if a.neg { -x } else { x }, if b.neg { -y } else { y });
        return Some(if x < y {
            Ordering::Less
        } else if x > y {
            Ordering::Greater
        } else {
            Ordering::Equal
        });
    }
    let less = if a.neg != b.neg {
        a.neg
    } else {
        let swap = a.exp < b.exp;
        let (x, y) = if swap { (b, a) } else { (a, b) };
        let m = shift::<T, N>(x.coeff, places(x.exp - y.exp, most));
        let (lo, borrow) = sub(m.0, y.coeff, false);
        if is_zero(&lo) && is_zero(&m.1) {
            if a.exp == b.exp {
                return Some(Ordering::Equal);
            }
            swap != a.neg
        } else {
            // Here x is smaller only without a high half.
            (borrow && is_zero(&m.1)) != (swap != a.neg)
        }
    };
    Some(if less {
        Ordering::Less
    } else {
        Ordering::Greater
    })
}

/// Multiply by a power of ten without rounding.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn scaled<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    power: i64,
) -> Option<([u64; N], Status)> {
    let Some(mut x) = decode::<T, N>(a) else {
        return None;
    };
    x.exp += power;
    if x.exp < T::P as i64 - 1 || x.exp > T::TOP {
        return None;
    }
    Some((encode::<T, N>(x, a.1), Status::EMPTY))
}

/// Set the exponent, rounding once if it increases. Also return the
/// conditions of that step. None stands for a result with too many digits.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn moved<T: Layout<N>, const N: usize>(
    x: Finite<N>,
    exp: i64,
    r: Rounding,
) -> Option<(Finite<N>, Status)> {
    let (gap, most) = (x.exp - exp, T::P as i64);
    let (mut coeff, mut flags) = (x.coeff, Status::EMPTY);
    if is_zero(&coeff) {
        // Only the exponent changes.
    } else if gap >= 0 {
        if gap >= most {
            return None;
        }
        let m = shift::<T, N>(coeff, gap);
        if !is_zero(&m.1) || !sub(m.0, T::LIMIT, false).1 {
            return None;
        }
        coeff = m.0;
    } else {
        flags = Status(Status::ROUNDED.0 | Status::INEXACT.0);
        coeff = if -gap > most {
            // Below a tenth of a unit.
            word(increments(x.neg, &[0; N], true, false, r) as u64)
        } else {
            let t = &T::CUT[-gap as usize];
            let (q, rem) = split((coeff, [0; N]), t);
            let lost = !is_zero(&rem);
            if !lost {
                flags = Status::ROUNDED;
            }
            nearest(x.neg, q, rem, &t.divisor, lost, true, r)
        };
    }
    let z = Finite {
        neg: x.neg,
        exp,
        coeff,
    };
    Some((z, flags))
}

/// Set the exponent and encode the result. None also stands for an invalid
/// result.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn rescale<T: Layout<N>, const N: usize>(
    x: Finite<N>,
    exp: i64,
    r: Rounding,
    dpd: bool,
) -> Option<([u64; N], Status)> {
    if exp < 0 || exp > T::TOP {
        return None;
    }
    let Some((z, flags)) = moved::<T, N>(x, exp, r) else {
        return None;
    };
    // A short coefficient can be subnormal below exponent P - 1.
    if exp < T::P as i64 - 1 && !is_zero(&z.coeff) {
        return None;
    }
    Some((encode::<T, N>(z, dpd), flags))
}

/// Round to a number of fractional places.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn quantize<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    places: i64,
    r: Rounding,
) -> Option<([u64; N], Status)> {
    let Some(x) = decode::<T, N>(a) else {
        return None;
    };
    rescale::<T, N>(x, T::BIAS.saturating_sub(places), r, a.1)
}

/// Round to an integer unless the exponent already makes it one.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn integral<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    r: Rounding,
) -> Option<([u64; N], Status)> {
    let Some(x) = decode::<T, N>(a) else {
        return None;
    };
    if x.exp >= T::BIAS {
        return Some((encode::<T, N>(x, a.1), Status::EMPTY));
    }
    rescale::<T, N>(x, T::BIAS, r, a.1)
}

/// Remove trailing zeros, up to a limit.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn strip<T: Layout<N>, const N: usize>(mut q: [u64; N], most: i64) -> ([u64; N], i64) {
    // Each decimal zero is also a binary one.
    let mut left = if q[0] == 0 {
        most
    } else {
        let twos = q[0].trailing_zeros() as i64;
        if twos < most { twos } else { most }
    };
    let mut zeros = 0;
    let mut step = T::P.next_power_of_two() as i64 / 2;
    while step > 0 && left > 0 {
        if step <= left {
            let (z, rem) = split((q, [0; N]), &T::CUT[step as usize]);
            if is_zero(&rem) {
                q = z;
                zeros += step;
                left -= step;
            }
        }
        step /= 2;
    }
    (q, zeros)
}

/// A truncated quotient of P digits.
struct Truncated<const N: usize> {
    /// Quotient of the magnitudes, with the exponent above Etiny.
    exp: i64,
    /// Its digits.
    coeff: [u64; N],
    /// Remainder.
    rem: [u64; N],
    /// Divisor of the same scale as the remainder.
    divisor: [u64; N],
    /// Zeros appended to the dividend.
    places: i64,
}

/// Divide two nonzero numbers without rounding, given the difference of their
/// exponents.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn truncated<T: Layout<N>, const N: usize>(
    x: [u64; N],
    y: [u64; N],
    exp: i64,
) -> Truncated<N> {
    // Full coefficients are already aligned. For shorter ones, compare at
    // a common length to choose the last place without a trial division.
    let full = !sub(x, T::DECADE, false).1 & !sub(y, T::DECADE, false).1;
    let (dx, dy) = if full {
        (T::P, T::P)
    } else {
        (digits((x, [0; N]), T::TEN), digits((y, [0; N]), T::TEN))
    };
    let (m, d, places) = if N == 1 {
        // Pad both words independently, avoiding a branch on their relative
        // lengths. The common scale cancels in the remainder comparison.
        let a = x[0] * limbs::TEN[T::P - dx];
        let b = y[0] * limbs::TEN[T::P - dy];
        let k = T::P - 1 + (a < b) as usize;
        let m = limbs::mul(word(a), word(limbs::TEN[k]));
        (m, word(b), k + dy - dx)
    } else if is_zero(&sub(x, word(1), false).0) {
        // For a reciprocal the scaled dividend is already in the table.
        // Only an exact power of ten needs the smaller shift.
        let less = sub(T::TEN[dy - 1].0, y, false).1;
        let k = T::P - 1 + dy - 1 + less as usize;
        (T::TEN[k], y, k)
    } else if dx > dy {
        // Align the divisor for the comparison only. Appending at most P - 1
        // places to x keeps a short divisor eligible for word division.
        let b = shift::<T, N>(y, (dx - dy) as i64).0;
        let k = T::P - 1 + dy - dx + sub(x, b, false).1 as usize;
        (shift::<T, N>(x, k as i64), y, k)
    } else {
        let a = if dx == dy {
            x
        } else {
            shift::<T, N>(x, (dy - dx) as i64).0
        };
        let less = sub(a, y, false).1;
        let m = limbs::mul(a, limbs::select(less, T::LIMIT, T::DECADE));
        (m, y, T::P - 1 + dy - dx + less as usize)
    };
    let z = if T::P <= 9 {
        // With at most 2P decimal digits, the dividend fits in one word.
        limbs::Quotient {
            quotient: word(m.0[0] / d[0]),
            rem: word(m.0[0] % d[0]),
            divisor: d,
            shift: 0,
        }
    } else if N == 2 && is_zero(&m.1) {
        // Short decimal96 and decimal128 dividends fit a native pair.
        let (n, b) = (limbs::pair(m.0), limbs::pair(d));
        let q = n / b;
        limbs::Quotient {
            quotient: limbs::unpair(q),
            rem: limbs::unpair(n - q * b),
            divisor: d,
            shift: 0,
        }
    } else {
        limbs::divide(m, d)
    };
    Truncated {
        exp: exp - places as i64,
        coeff: z.quotient,
        rem: z.rem,
        divisor: z.divisor,
        places: places as i64,
    }
}

/// Divide, rounding once. The first operand selects the encoding.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn quotient<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
    r: Rounding,
) -> Option<([u64; N], Status)> {
    let dpd = a.1;
    let (Some(a), Some(b)) = (decode::<T, N>(a), decode::<T, N>(b)) else {
        return None;
    };
    let neg = a.neg != b.neg;
    let exp = a.exp - b.exp + T::BIAS;
    if is_zero(&b.coeff) {
        return None;
    }
    if is_zero(&a.coeff) || is_zero(&sub(b.coeff, word(1), false).0) {
        return round::<T, N>(neg, (a.coeff, [0; N]), exp, r, dpd);
    }
    if is_zero(&sub(a.coeff, b.coeff, false).0) {
        return round::<T, N>(neg, (word(1), [0; N]), exp, r, dpd);
    }
    let Truncated {
        mut exp,
        coeff: mut q,
        rem,
        divisor,
        places,
    } = truncated::<T, N>(a.coeff, b.coeff, exp);
    if is_zero(&rem) {
        let (q, zeros) = strip::<T, N>(q, places);
        return round::<T, N>(neg, (q, [0; N]), exp + zeros, r, dpd);
    }
    if exp < 0 || exp >= T::TOP {
        return None;
    }
    q = nearest(neg, q, rem, &divisor, true, false, r);
    if is_zero(&sub(q, T::LIMIT, false).0) {
        q = T::DECADE;
        exp += 1;
    }
    let flags = Status(Status::ROUNDED.0 | Status::INEXACT.0);
    let x = Finite { neg, exp, coeff: q };
    Some((encode::<T, N>(x, dpd), flags))
}

/// Exact remainder of truncating division by a nonzero number. None stands
/// for a quotient with more than P digits.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn reduced<T: Layout<N>, const N: usize>(a: Finite<N>, b: Finite<N>) -> Option<Finite<N>> {
    let (p, gap) = (T::P as i64, a.exp - b.exp);
    let mut z = a;
    if is_zero(&a.coeff) {
        z.exp = if gap < 0 { a.exp } else { b.exp };
    } else {
        let (mut m, mut y) = ((a.coeff, [0; N]), b.coeff);
        if gap != 0 {
            let len = digits((y, [0; N]), T::TEN) as i64 - digits(m, T::TEN) as i64;
            if gap > 0 {
                if gap > p + len {
                    return None;
                }
                m = raise::<T, N>(m, gap as usize);
                z.exp = b.exp;
            } else if len - gap > 0 {
                // The dividend is smaller than the divisor.
                return Some(z);
            } else {
                y = shift::<T, N>(y, -gap).0;
            }
        }
        let short = N > 1 && limbs::is_word(&m.0) && limbs::is_word(&y) && is_zero(&m.1);
        if short && T::P > 19 {
            // Here any quotient has at most P digits.
            z.coeff = word(m.0[0] % y[0]);
        } else {
            // The quotient has at most P + 1 digits.
            let q = limbs::divide(m, y);
            if !sub(q.quotient, T::LIMIT, false).1 {
                return None;
            }
            z.coeff = limbs::unshift(q.rem, q.shift);
        }
    }
    Some(z)
}

/// Remainder of truncating division, which is exact. The first operand
/// selects the encoding. None also stands for an invalid result.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn remainder<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
) -> Option<([u64; N], Status)> {
    let dpd = a.1;
    let (Some(a), Some(b)) = (decode::<T, N>(a), decode::<T, N>(b)) else {
        return None;
    };
    if is_zero(&b.coeff) {
        return None;
    }
    let Some(z) = reduced::<T, N>(a, b) else {
        return None;
    };
    // The result can be subnormal below exponent P - 1.
    if z.exp < T::P as i64 - 1 && !is_zero(&z.coeff) {
        return None;
    }
    Some((encode::<T, N>(z, dpd), Status::EMPTY))
}

/// Square root, rounding once.
///
/// The radicand gets 2 P - 1 or 2 P digits, so that the integer root has P.
/// No root is halfway between two integers, because q² + q + 1/4 is not an
/// integer. Every root is a normal number.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn sqrt<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    r: Rounding,
) -> Option<([u64; N], Status)> {
    let dpd = a.1;
    let Some(mut x) = decode::<T, N>(a) else {
        return None;
    };
    // The arithmetic shift rounds an odd negative exponent down.
    let unbiased = x.exp - T::BIAS;
    let ideal = (unbiased >> 1) + T::BIAS;
    if is_zero(&x.coeff) {
        x.exp = ideal;
        return Some((encode::<T, N>(x, dpd), Status::EMPTY));
    }
    if x.neg {
        return None;
    }
    // A short square needs no zeros. An odd exponent lends one digit.
    let (m, high) = scale(x.coeff, if unbiased & 1 == 0 { 1 } else { 10 }, 0);
    if high == 0
        && limbs::is_word(&m)
        && let Some(q) = limbs::square_root(m[0])
    {
        x.exp = ideal;
        x.coeff = word(q);
        return Some((encode::<T, N>(x, dpd), Status::EMPTY));
    }
    let len = digits((x.coeff, [0; N]), T::TEN) as i64;
    let places = 2 * T::P as i64 - len;
    let places = places - ((unbiased - places) & 1);
    let m = mul_wide(x.coeff, &T::TEN[places as usize]);
    let (mut q, rem) = limbs::decimal_root(m);
    x.exp = ((unbiased - places) >> 1) + T::BIAS;
    let mut flags = Status::EMPTY;
    if is_zero(&rem) {
        let (z, zeros) = strip::<T, N>(q, ideal - x.exp);
        q = z;
        x.exp += zeros;
    } else {
        flags = Status(Status::ROUNDED.0 | Status::INEXACT.0);
        let above = sub(q, rem, false).1;
        q = add(q, [0; N], increments(false, &q, !above, false, r)).0;
        if is_zero(&sub(q, T::LIMIT, false).0) {
            q = T::DECADE;
            x.exp += 1;
        }
    }
    x.coeff = q;
    Some((encode::<T, N>(x, dpd), flags))
}

#[cfg(test)]
mod tests;

#[cfg(test)]
#[allow(long_running_const_eval)]
mod boundary_width {
    use super::{Finite, Layout, decode, encode, layouts, limbs};
    crate::limbs::tables!(7, 270, 135);
    layouts!(7, 115, 115: K416 416);
    // Check raw fields independently of the round trip, including steering.
    #[test]
    fn bid416_cross_limb_fields() {
        let f = Finite {
            neg: false,
            exp: K416::BIAS,
            coeff: limbs::word(1),
        };
        assert_eq!(
            encode::<K416, 7>(f, false),
            [1, 0, 0, 0, 0, 0x8000_0000_0000_0000, 0x3000_0038]
        );
        for exp in [0, 1, 2, K416::BIAS, K416::TOP - 1, K416::TOP] {
            for neg in [false, true] {
                for coeff in [
                    limbs::word(0),
                    limbs::word(1),
                    limbs::sub(K416::LIMIT, limbs::word(1), false).0,
                ] {
                    let f = Finite { exp, coeff, neg };
                    let bits = encode::<K416, 7>(f, false);
                    let g = decode::<K416, 7>((bits, false)).unwrap();
                    assert_eq!((g.exp, g.coeff, g.neg), (exp, coeff, neg));
                    assert_eq!(bits[6] >> 31, neg as u64);
                    assert_eq!(bits[6] & 0x7fff_ffff, exp as u64 >> 1);
                    assert_eq!(bits[5] >> 63, exp as u64 & 1);
                }
            }
        }
        let noncanonical =
            decode::<K416, 7>(([1, 0, 0, 0, 0, 0xe000_0000_0000_0000, 0xe000_0000], false))
                .unwrap();
        assert_eq!(
            (noncanonical.neg, noncanonical.exp, noncanonical.coeff),
            (true, 7, [0; 7])
        );
        for dpd in [true, false] {
            let bits = encode::<K416, 7>(f, dpd);
            let g = decode::<K416, 7>((bits, dpd)).unwrap();
            assert_eq!(
                (g.exp, g.coeff, g.neg),
                (f.exp, f.coeff, f.neg),
                "dpd={dpd}, bits={bits:x?}"
            );
        }
    }
}
