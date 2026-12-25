//! Steps of the final rounding.
//!
//! [`places`] chooses the number of digits to drop, [`cut`] drops them and
//! rounds once, and [`topped`] applies the upper exponent limit. [`round`]
//! combines them. Verus checks this file for every layout.
#![expect(
    clippy::indexing_slicing,
    reason = "Verus checks every index in this file"
)]

use core::cmp::Ordering;

#[cfg(verus_keep_ghost)]
use vstd::{
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg, SpecOrd, SpecSub,
        View, int, proof, proof_decl, verus_spec,
    },
    slice::SliceAdditionalSpecFns,
};

use super::super::{kernel::Layout, rounding::conditions};
use crate::{
    Rounding, Status,
    limbs::{
        Pair, add, digits, double, increments, is_zero, mul_low, split, split_far, sub, sub_pair,
        word,
    },
};
#[cfg(verus_keep_ghost)]
use crate::{
    contract::{flags, increment},
    limb_cuts as cuts,
    limb_loops::whole,
    limb_rounding::{self as rounding, outcome, shape, side, tables, ten},
    limb_steps::{self as math, bit, value, weight},
};

/// The number (m + t) × 10^e, where 0 < t < 1 if there is a tail, and t = 0
/// otherwise.
///
/// A tail needs a nonzero m with explicit guard digits, so that rounding
/// drops at least one digit of m. The exponent stays 2^22 away from the ends
/// of an i64.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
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
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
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

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
impl<const N: usize> Rounded<N> {
    /// A finite number.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        ensures z == (Self { neg, infinite: false, coeff, e }),
    ))]
    pub(super) const fn finite(neg: bool, coeff: [u64; N], e: i64) -> Self {
        Self {
            neg,
            infinite: false,
            coeff,
            e,
        }
    }
}

/// Low limbs of a machine integer. The others are zero.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires N > 0, N == 1 ==> x <= u64::MAX,
    ensures value(z,N as int) == x,
))]
pub(super) const fn native<const N: usize>(x: u128) -> [u64; N] {
    #[cfg(verus_keep_ghost)]
    proof! { math::halves(x); }
    let mut z = word(x as u64);
    if N > 1 {
        z[1] = (x >> 64) as u64;
    }
    #[cfg(verus_keep_ghost)]
    proof! { rounding::few_limbs(z,x); }
    z
}

/// Extend with zeros, or drop high limbs that are zero.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires value(a,M as int) < weight(N as int),
    ensures value(z,N as int) == value(a,M as int),
))]
pub(super) const fn resize<const M: usize, const N: usize>(a: [u64; M]) -> [u64; N] {
    let (mut z, mut i) = ([0; N], 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= M, i <= N, forall|k: int| 0 <= k < i ==> z[k] == a[k],
            forall|k: int| i <= k < N ==> z[k] == 0,
        decreases M-i,
    ))]
    while i < M && i < N {
        z[i] = a[i];
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { rounding::resized(a,z,i as int); }
    z
}

/// [`round`] if the number already fits and is not subnormal, or else None.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires shape::<T,N>(),
    ensures ({ let (m,p,emax,e) = (whole(x.m.0,x.m.1),T::P as int,T::EMAX as int,x.e as int);
        z.is_some() == (!x.tail && 1-emax <= e <= emax+1-p && m < ten(p))
        && (z matches Some(z) ==> forall|r: Rounding| #[trigger] outcome(p,emax,x.neg,m,e,x.tail,r,rounding::seen(z.0),z.1.0)) }),
))]
pub(super) const fn fitted<T: Layout<N>, const N: usize>(
    x: &Unrounded<N>,
) -> Option<(Rounded<N>, Status)> {
    #[cfg(verus_keep_ghost)]
    proof! {
        rounding::fits::<T,N>(T::P as int);
        rounding::empty(x.m.0,x.m.1);
        math::bounded(x.m.0,N as int); math::bounded(x.m.1,N as int);
        cuts::pair_below(x.m.0,x.m.1);
        if whole(x.m.0,x.m.1) < weight(N as int) { rounding::halved(x.m.0,x.m.1); }
        if value(x.m.1,N as int) == 0 { assert(0*weight(N as int) == 0); }
    }
    if x.tail
        || x.e < T::NORMAL
        || x.e > T::HIGH
        || !is_zero(&x.m.1)
        || !sub(x.m.0, T::LIMIT, false).1
    {
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! { rounding::untouched(T::P as int,T::EMAX as int,x.neg,whole(x.m.0,x.m.1),x.e as int); }
    Some((Rounded::finite(x.neg, x.m.0, x.e), Status::EMPTY))
}

/// [`round`] if the number has more than P digits and the result is away from
/// the exponent limits, or else None. Keep this code and its stack frame out
/// of the path of numbers that fit.
#[inline(never)]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires shape::<T,N>(), tables::<C,M>(), T::P <= C::CUT@.len()-3,
        rounding::input(T::P as int,T::EMAX as int,whole(x.m.0,x.m.1),x.e as int,x.tail),
        i64::MIN+T::P <= x.e <= i64::MAX-155,
    ensures ({ let (m,p,emax,e) = (whole(x.m.0,x.m.1),T::P as int,T::EMAX as int,x.e as int);
        z.is_some() == (rounding::count(m) > p && 2-emax-p <= e+rounding::count(m)-p < emax+1-p)
        && (z matches Some(z) ==> outcome(p,emax,x.neg,m,e,x.tail,r,rounding::seen(z.0),z.1.0)) }),
))]
pub(super) const fn shortened<T, C, const N: usize, const M: usize>(
    x: Unrounded<M>,
    r: Rounding,
) -> Option<(Rounded<N>, Status)>
where
    T: Layout<N>,
    C: Layout<M>,
{
    let len = digits(x.m, C::TEN) as i64;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (m, p, emax) = (whole(x.m.0,x.m.1),T::P as int,T::EMAX as int);
        cuts::pair_below(x.m.0,x.m.1);
        rounding::one();
        if m > 0 { rounding::counted(m,len as int); }
    }
    let excess = len - T::P as i64;
    let e = x.e + excess;
    // A coefficient of P digits is normal even at Etiny. Leave room for a
    // carry at the top.
    if excess <= 0 || e < T::LOW || e >= T::HIGH {
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        rounding::quotient(p,emax,m,len as int,x.e as int);
        rounding::leading(m,excess as int,p);
        rounding::fits::<T,N>(p);
        rounding::fits::<C,M>(p);
        rounding::widened(m,excess as int,p,C::CUT@.len()-3);
    }
    let (q, lost) = cut::<C, M>(x, excess, r);
    let z = regular::<T, N>(x.neg, resize(q), e, lost);
    #[cfg(verus_keep_ghost)]
    proof! {
        let raw = value(q,M as int);
        rounding::settled(p,emax,x.neg,m,x.e as int,x.tail,r,raw,if raw == ten(p) { ten(p-1) } else { raw },
            e+bit(raw == ten(p)),false,rounding::seen(z.0),z.1.0);
    }
    Some(z)
}

/// Finish a rounded coefficient from 10^(P - 1) through 10^P, with an
/// exponent from Etiny through Etop - 1. At least one digit was dropped.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires shape::<T,N>(), ten(T::P-1) <= value(q,N as int) <= ten(T::P as int), T::LOW <= e < T::HIGH,
    ensures ({ let carry = value(q,N as int) == ten(T::P as int);
        rounding::seen(z.0) == (rounding::Seen { neg, infinite: false,
            coeff: if carry { ten(T::P-1) } else { value(q,N as int) }, e: e+bit(carry) })
        && z.1.0 == flags(false,true,lost,false,false) }),
))]
pub(super) const fn regular<T: Layout<N>, const N: usize>(
    neg: bool,
    q: [u64; N],
    e: i64,
    lost: bool,
) -> (Rounded<N>, Status) {
    #[cfg(verus_keep_ghost)]
    proof! { rounding::both_flags(); }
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
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires shape::<T,N>(), value(q,N as int) <= ten(T::P as int), e < i64::MAX,
    ensures value(z.0,N as int) == if value(q,N as int) == ten(T::P as int) { ten(T::P-1) } else { value(q,N as int) },
        z.1 == if value(q,N as int) == ten(T::P as int) { e+1 } else { e as int },
))]
const fn carried<T: Layout<N>, const N: usize>(q: [u64; N], e: i64) -> ([u64; N], i64) {
    #[cfg(verus_keep_ghost)]
    proof! { math::bounded(q,N as int); math::bounded(T::LIMIT,N as int); }
    if is_zero(&sub(q, T::LIMIT, false).0) {
        (T::DECADE, e + 1)
    } else {
        (q, e)
    }
}

/// The least number of places, from zero, that leaves at most P digits and
/// an exponent of at least Etiny.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires shape::<T,N>(), 1 <= len <= 155, i64::MIN+T::P <= e <= i64::MAX-155,
    ensures z == rounding::dropped(T::P as int,T::EMAX as int,len as int,e as int),
))]
const fn places<T: Layout<N>, const N: usize>(len: i64, e: i64) -> i64 {
    let excess = len - T::P as i64;
    let excess = if excess > 0 { excess } else { 0 };
    if e + excess < T::LOW {
        T::LOW - e
    } else {
        excess
    }
}

/// Divide by 10^places. Return the quotient and whether the remainder is zero,
/// below half of the divisor and equal to half of it.
///
/// The number of places is positive and has a table entry in C. The quotient
/// is below 10^P for the largest precision P that shares the tables.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires tables::<C,M>(), 1 <= places < C::FIRST+C::FAR@.len(),
        whole(m.0,m.1) < ten(places as int)*ten(C::CUT@.len()-3),
    ensures ({ let (x,d) = (whole(m.0,m.1),ten(places as int));
        value(z.0,M as int) == x/d && z.1 == (x%d == 0) && z.2 == (2*(x%d) < d) && z.3 == (2*(x%d) == d) }),
))]
const fn divided<C: Layout<M>, const M: usize>(
    m: Pair<M>,
    places: usize,
) -> ([u64; M], bool, bool, bool) {
    #[cfg(verus_keep_ghost)]
    proof! { rounding::limits::<M>(); rounding::proper(whole(m.0,m.1),places as int); }
    if places < C::CUT.len() {
        let t = &C::CUT[places];
        #[cfg(verus_keep_ghost)]
        proof! { rounding::covered_near(*t,places as int,C::CUT@.len()-3,whole(m.0,m.1)); }
        let (q, rem) = split(m, t);
        let (gap, below) = sub(double(rem, false).0, t.divisor, false);
        return (q, is_zero(&rem), below, is_zero(&gap));
    }
    let d = &C::TEN[places];
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(cuts::is_ten(C::TEN@[places as int],places as int));
        rounding::covered_far(C::FAR@[places-C::FIRST],places as int,C::CUT@.len()-3,whole(m.0,m.1));
    }
    let (q, rem) = split_far(m, &C::FAR[places - C::FIRST], d);
    let (lo, carry) = double(rem.0, false);
    let (hi, _) = double(rem.1, carry);
    #[cfg(verus_keep_ghost)]
    proof! { rounding::doubled_pair(rem,lo,hi,carry,ten(places as int)); }
    let (gap, below) = sub_pair((lo, hi), d);
    #[cfg(verus_keep_ghost)]
    proof! { rounding::empty(rem.0,rem.1); rounding::empty(gap.0,gap.1); cuts::pair_below(gap.0,gap.1); }
    let exact = is_zero(&rem.0) && is_zero(&rem.1);
    (q, exact, below, is_zero(&gap.0) && is_zero(&gap.1))
}

/// Drop places from a nonzero number and round once. Also report whether the
/// discarded part was nonzero.
///
/// At least one place is dropped, and the quotient is below 10^P for the
/// precision P of C.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires tables::<C,M>(), 1 <= places, 0 < whole(x.m.0,x.m.1),
        whole(x.m.0,x.m.1) < ten(places as int)*ten(C::CUT@.len()-3),
    ensures ({ let (m,d) = (whole(x.m.0,x.m.1),ten(places as int));
        z.1 == (m%d != 0 || x.tail)
        && value(z.0,M as int) == m/d+bit(z.1 && increment(r,x.neg,m/d,side(m%d,d,x.tail))) }),
))]
const fn cut<C: Layout<M>, const M: usize>(
    x: Unrounded<M>,
    places: i64,
    r: Rounding,
) -> ([u64; M], bool) {
    let most = (C::FIRST + C::FAR.len() - 1) as i64;
    let (mut m, mut left, mut lost) = (x.m, places, x.tail);
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (all, p) = (whole(x.m.0,x.m.1),C::CUT@.len()-3);
        rounding::reach::<C,M>(x.m);
        rounding::limits::<M>();
    }
    if left > most {
        // The remainder joins the tail, since at least one place is left. No
        // magnitude has more than 16 digits above the largest cut.
        let (q, exact, ..) = divided::<C, M>(m, most as usize);
        lost |= !exact;
        m = (q, [0; M]);
        left -= most;
        #[cfg(verus_keep_ghost)]
        proof! {
            rounding::blank(q,m.1);
            rounding::first_cut(all,most as int,left as int,p);
            rounding::two_cuts(all,most as int,left as int,x.tail);
        }
        if left > most {
            #[cfg(verus_keep_ghost)]
            proof! {
                rounding::far_below(all/ten(most as int),left as int,p);
                rounding::proper(all,places as int);
                rounding::unit::<M>();
            }
            // A nonzero number far below a tenth of a unit.
            let up = increments(x.neg, &[0; M], true, false, r);
            return (word(up as u64), true);
        }
    }
    let (q, exact, below, tie) = divided::<C, M>(m, left as usize);
    // Half a unit is an integer, so that a tail matters only to a tie.
    let tie = tie && !lost;
    lost |= !exact;
    #[cfg(verus_keep_ghost)]
    proof! { rounding::narrow(whole(m.0,m.1),left as int,p); }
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
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires shape::<T,N>(), tables::<C,M>(), T::P <= C::CUT@.len()-3,
        rounding::input(T::P as int,T::EMAX as int,whole(x.m.0,x.m.1),x.e as int,x.tail),
    ensures outcome(T::P as int,T::EMAX as int,x.neg,whole(x.m.0,x.m.1),x.e as int,x.tail,r,rounding::seen(z.0),z.1.0),
))]
pub(crate) const fn round<T, C, const N: usize, const M: usize>(
    x: Unrounded<M>,
    r: Rounding,
) -> (Rounded<N>, Status)
where
    T: Layout<N>,
    C: Layout<M>,
{
    let (low, high) = (T::LOW, T::HIGH);
    #[cfg(verus_keep_ghost)]
    proof! { rounding::limits::<N>(); rounding::one(); }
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
        let z = (Rounded::finite(x.neg, [0; N], e), flags);
        #[cfg(verus_keep_ghost)]
        proof! {
            rounding::settled_zero(T::P as int,T::EMAX as int,x.neg,x.e as int,x.tail,r,rounding::seen(z.0),flags.0);
        }
        return z;
    }
    #[cfg(verus_keep_ghost)]
    proof! { rounding::empty(x.m.0,x.m.1); cuts::pair_below(x.m.0,x.m.1); }
    let len = digits(x.m, C::TEN) as i64;
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (m, p, emax) = (whole(x.m.0,x.m.1),T::P as int,T::EMAX as int);
        rounding::counted(m,len as int);
        let ghost drop = rounding::dropped(p,emax,len as int,x.e as int);
        rounding::quotient(p,emax,m,len as int,x.e as int);
        rounding::fits::<T,N>(p);
        rounding::fits::<C,M>(p);
        rounding::widened(m,drop,p,C::CUT@.len()-3);
        if drop == 0 { rounding::halved(x.m.0,x.m.1); }
    }
    let tiny = x.e + len - 1 < 1 - T::EMAX;
    let n = places::<T, N>(len, x.e);
    debug_assert!(n > 0 || !x.tail);
    let (q, lost) = if n == 0 {
        (x.m.0, false)
    } else {
        cut::<C, M>(x, n, r)
    };
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost (d, up) = (ten(drop),lost && increment(r,x.neg,m/ten(drop),side(m%ten(drop),ten(drop),x.tail)));
        let ghost raw = m/d+bit(up);
        assert(value(q,M as int) == raw);
    }
    let (q, e) = carried::<T, N>(resize(q), x.e + n);
    #[cfg(verus_keep_ghost)]
    proof! {
        rounding::unit::<N>();
        assert(raw == 0 ==> e == T::LOW);
    }
    let Some((coeff, z)) = topped::<T, N>(q, e) else {
        let z = if r.increment(x.neg, 9, Ordering::Greater) {
            Rounded {
                infinite: true,
                ..Rounded::finite(x.neg, [0; N], 0)
            }
        } else {
            Rounded::finite(x.neg, sub(T::LIMIT, word(1), false).0, high)
        };
        let flags = conditions(false, n > 0, lost, tiny, true);
        #[cfg(verus_keep_ghost)]
        proof! {
            rounding::settled(p,emax,x.neg,m,x.e as int,x.tail,r,raw,value(q,N as int),e as int,true,
                rounding::seen(z),flags.0);
        }
        return (z, flags);
    };
    // A zero left by underflow is at the lower limit.
    let clamped = z != e || is_zero(&coeff);
    let flags = conditions(clamped, n > 0, lost, tiny, false);
    let z = Rounded::finite(x.neg, coeff, z);
    #[cfg(verus_keep_ghost)]
    proof! {
        rounding::settled(p,emax,x.neg,m,x.e as int,x.tail,r,raw,value(q,N as int),e as int,false,
            rounding::seen(z),flags.0);
    }
    (z, flags)
}

/// Lower the exponent to Etop by appending zeros. None if the coefficient
/// then has more than P digits. A coefficient above Etop is nonzero.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires shape::<T,N>(), value(q,N as int) < ten(T::P as int), T::LOW <= e <= i64::MAX-T::P+1,
        e > T::HIGH ==> value(q,N as int) > 0,
    ensures ({ let (x,high) = (value(q,N as int),T::HIGH as int); match z {
        None => e > high && x*ten(e-high) >= ten(T::P as int),
        Some((c,f)) => if e <= high { c == q && f == e }
            else { value(c,N as int) == x*ten(e-high) && x*ten(e-high) < ten(T::P as int) && f == high },
    }}),
))]
const fn topped<T: Layout<N>, const N: usize>(q: [u64; N], e: i64) -> Option<([u64; N], i64)> {
    #[cfg(verus_keep_ghost)]
    proof! { rounding::fits::<T,N>(T::P as int); rounding::limits::<N>(); }
    let zeros = e - T::HIGH;
    if zeros <= 0 {
        return Some((q, e));
    }
    let zero = [0; N];
    let len = digits((q, zero), T::TEN) as i64;
    #[cfg(verus_keep_ghost)]
    proof! {
        rounding::blank(q,zero);
        rounding::appended(value(q,N as int),len as int,zeros as int,T::P as int);
    }
    if len + zeros > T::P as i64 {
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(cuts::is_ten(T::TEN@[zeros as int],zeros as int));
        rounding::lower_half(T::TEN@[zeros as int],value(q,N as int),ten(T::P as int));
    }
    // One digit leaves room for at most P - 1 zeros.
    Some((mul_low(q, T::TEN[zeros as usize].0), T::HIGH))
}
