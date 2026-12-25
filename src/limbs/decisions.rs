//! Rounding decisions on limbs. Verus checks this file for every limb count.
#![expect(
    clippy::indexing_slicing,
    reason = "Verus checks every index in this file"
)]

use core::cmp::Ordering;

use crate::Rounding;

/// Last decimal digit from its residues modulo two and five. The radix
/// 2^64 is one modulo five.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn last_digit<const N: usize>(a: &[u64; N]) -> u8 {
    // Fold the limbs with an end-around carry, then divide once.
    let (mut sum, mut c, mut i) = (a[0], false, 1);
    while i < N {
        let (s, x) = sum.overflowing_add(a[i]);
        let (s, y) = s.overflowing_add(c as u64);
        sum = s;
        c = x | y;
        i += 1;
    }
    let five = (sum % 5) as u8 + c as u8;
    let five = if five >= 5 { five - 5 } else { five };
    if five % 2 == (a[0] % 2) as u8 {
        five
    } else {
        five + 5
    }
}

/// Whether an inexact quotient rounds away from zero. The discarded part is
/// below half a unit, half a unit or above it.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(crate) const fn increments<const N: usize>(
    neg: bool,
    q: &[u64; N],
    below: bool,
    tie: bool,
    r: Rounding,
) -> bool {
    match r {
        Rounding::HalfEven => return (!below & !tie) | (tie & (q[0] & 1 == 1)),
        Rounding::HalfUp => return !below,
        Rounding::HalfDown => return !below & !tie,
        _ => {}
    }
    let half = if below {
        Ordering::Less
    } else if tie {
        Ordering::Equal
    } else {
        Ordering::Greater
    };
    r.increment(neg, last_digit(q), half)
}
