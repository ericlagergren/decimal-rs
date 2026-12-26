//! Exact sums and products, rounded once. Verus checks this file for up to
//! eight limbs.
#![expect(
    clippy::indexing_slicing,
    reason = "Verus checks every index in this file"
)]

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::power::pow,
    array::ArrayAdditionalSpecFns,
    prelude::{
        SpecAdd, SpecBitOr, SpecBitXor, SpecEuclideanMod, SpecEuclideanOrRealDiv, SpecMul, SpecNeg,
        SpecOrd, SpecShl, SpecShr, SpecSub, View, int, nat, proof, proof_decl, verus_spec,
    },
    slice::SliceAdditionalSpecFns,
};

use super::{
    cuts::{TEN, is_zero, split},
    decisions::last_digit,
    nearest::{Limits, Rounded, round},
    product::mul,
    steps::{add, scale, word},
};
use crate::Rounding;
#[cfg(verus_keep_ghost)]
use crate::{
    limb_align::{self as align, fits, jammed, magnitude, signed},
    limb_cuts::{self as cuts, tens},
    limb_loops::whole,
    limb_nearest as near,
    limb_steps::{self as math, bit, value, weight},
};

/// Complement every limb if the flag is set.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    ensures value(z,N as int) == if flag { weight(N as int)-1-value(a,N as int) } else { value(a,N as int) },
))]
const fn flip<const N: usize>(a: [u64; N], flag: bool) -> [u64; N] {
    let (mask, mut z, mut i) = (0u64.wrapping_sub(flag as u64), a, 0);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= N, mask == if flag { 18446744073709551615u64 } else { 0 },
            forall|j: int| i <= j < N ==> z[j] == a[j],
            value(z,i as int) == if flag { weight(i as int)-1-value(a,i as int) } else { value(a,i as int) },
        decreases N-i,
    ))]
    while i < N {
        #[cfg(verus_keep_ghost)]
        proof_decl! { let ghost old = z; }
        z[i] ^= mask;
        #[cfg(verus_keep_ghost)]
        proof! {
            math::frame(old,z,i as int);
            align::flipped(a[i as int],mask);
            align::flipped_column(a[i as int] as int,weight(i as int));
        }
        i += 1;
    }
    z
}

/// Add b to or subtract it from a, as 2N-limb magnitudes. Return the
/// magnitude of the result and whether it was negative. With one limb both
/// operands must stay below 2^126.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires N > 0, N == 1 ==> whole(a.0,a.1) < align::HALF && whole(b.0,b.1) < align::HALF,
        !subtract ==> whole(a.0,a.1)+whole(b.0,b.1) < weight(N as int)*weight(N as int),
    ensures ({ let s = whole(a.0,a.1)+signed(subtract,whole(b.0,b.1));
        z.2 == (s < 0) && whole(z.0,z.1) == magnitude(s) }),
))]
pub(crate) const fn accumulate<const N: usize>(
    a: ([u64; N], [u64; N]),
    b: ([u64; N], [u64; N]),
    subtract: bool,
) -> ([u64; N], [u64; N], bool) {
    let (lo, hi) = a;
    if N == 1 {
        #[cfg(verus_keep_ghost)]
        proof! {
            align::one_limb(lo,hi);
            align::one_limb(b.0,b.1);
            math::join(hi[0],lo[0]);
            math::join(b.1[0],b.0[0]);
        }
        // One signed word avoids the carries between limbs.
        let x = ((hi[0] as u128) << 64 | lo[0] as u128) as i128;
        let y = ((b.1[0] as u128) << 64 | b.0[0] as u128) as i128;
        let z = x + if subtract { -y } else { y };
        let m = (if z < 0 { -z } else { z }) as u128;
        let (lo, hi) = (word(m as u64), word((m >> 64) as u64));
        #[cfg(verus_keep_ghost)]
        proof! { math::halves(m); align::one_limb(lo,hi); }
        return (lo, hi, z < 0);
    }
    let zero = [0; N];
    let (x, y) = (flip(b.0, subtract), flip(b.1, subtract));
    let (lo, middle) = add(lo, x, subtract);
    let (hi, c) = add(hi, y, middle);
    // A subtraction without a carry is a negative number in two's complement.
    let negative = subtract && !c;
    let (low, carry) = add(flip(lo, negative), zero, negative);
    let (high, _last) = add(flip(hi, negative), zero, carry);
    #[cfg(verus_keep_ghost)]
    proof! {
        math::zeros(zero,0,N as int);
        align::added(a.0,a.1,b.0,b.1,lo,hi,middle,c,subtract);
        align::restored(lo,hi,low,high,carry,_last,negative);
    }
    (low, high, negative)
}

/// Append zeros. One word holds the usual power.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 1024, tens(ten@), 0 <= places < ten.len(), pow(10,places as nat) < weight(N as int),
    ensures whole(z.0,z.1) == value(coeff,N as int)*pow(10,places as nat),
))]
pub(crate) const fn append<const N: usize>(
    coeff: [u64; N],
    places: i64,
    ten: &[([u64; N], [u64; N])],
) -> ([u64; N], [u64; N]) {
    #[cfg(verus_keep_ghost)]
    proof! { align::short_power(ten@,places as int); cuts::word_powers(); }
    if N == 1 || places <= 19 {
        let (lo, c) = scale(coeff, TEN[places as usize], 0);
        let hi = word(c);
        #[cfg(verus_keep_ghost)]
        proof! { align::one_word(hi); }
        (lo, hi)
    } else {
        mul(coeff, ten[places as usize].0)
    }
}

/// Drop the last places of a coefficient. A nonzero tail moves the last
/// digit off 0 and 5, so that it neither looks exact nor completes a tie.
#[cold]
#[inline(never)]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 8, fits(*f), 1 <= places, value(coeff,N as int) < pow(10,f.p as nat),
    ensures value(z,N as int) == jammed(value(coeff,N as int),pow(10,places as nat)),
))]
const fn jam<const N: usize>(coeff: [u64; N], places: i64, f: &Limits<'_, N>) -> [u64; N] {
    #[cfg(verus_keep_ghost)]
    proof! { math::bounded(coeff,N as int); }
    if places > f.p as i64 {
        // Below a tenth of a unit.
        let z = word(!is_zero(&coeff) as u64);
        #[cfg(verus_keep_ghost)]
        proof! { align::one_word(z); align::far_below(value(coeff,N as int),f.p as int,places as int); }
        return z;
    }
    let zero = [0; N];
    let (m, t) = ((coeff, zero), &f.cut[places as usize]);
    #[cfg(verus_keep_ghost)]
    proof! {
        math::zeros(zero,0,N as int);
        cuts::units(weight(N as int));
        align::near_cut(*f,value(coeff,N as int),places as int);
        assert(whole(m.0,m.1) == value(coeff,N as int));
    }
    let (q, rem) = split(m, t);
    let sticky = !is_zero(&rem) && matches!(last_digit(&q), 0 | 5);
    let z = add(q, zero, sticky).0;
    #[cfg(verus_keep_ghost)]
    proof! { math::bounded(z,N as int); align::last_of_ten(value(q,N as int)); }
    z
}

/// Add two signed magnitudes with the same exponent and round once. Return
/// the sign separately, since an overflow depends on it too.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 8, near::valid(*f), -near::FAR <= exp <= near::FAR,
        whole(m.0,m.1)+whole(b.0,b.1) < pow(10,(f.p+f.cut.len()-1) as nat),
        N == 1 ==> whole(m.0,m.1) < align::HALF && whole(b.0,b.1) < align::HALF,
    ensures align::settles(*f,neg,minus,signed(neg,whole(m.0,m.1))+signed(minus,whole(b.0,b.1)),exp as int,r,z),
))]
pub(crate) const fn combine<const N: usize>(
    neg: bool,
    m: ([u64; N], [u64; N]),
    minus: bool,
    b: ([u64; N], [u64; N]),
    exp: i64,
    r: Rounding,
    f: &Limits<'_, N>,
) -> (bool, Option<Rounded<N>>) {
    #[cfg(verus_keep_ghost)]
    proof! { align::table_room(*f); align::positive(m.0,m.1); align::positive(b.0,b.1); }
    let (lo, hi, negative) = accumulate(m, b, neg != minus);
    #[cfg(verus_keep_ghost)]
    proof! { align::positive(lo,hi); }
    let neg = if neg != minus && is_zero(&lo) && is_zero(&hi) {
        // Exact cancellation is negative only when rounding down.
        matches!(r, Rounding::Floor)
    } else {
        neg != negative
    };
    (neg, round(neg, (lo, hi), exp, r, f))
}

/// Add two numbers and round once. Each has a sign, a coefficient of at most
/// P digits and an exponent.
///
/// The operand with the smaller exponent keeps at most P + 1 places below
/// the other.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 8, fits(*f), 0 <= a.2 <= near::FAR, 0 <= b.2 <= near::FAR,
        value(a.1,N as int) < pow(10,f.p as nat), value(b.1,N as int) < pow(10,f.p as nat),
    ensures align::settles(*f,a.0,b.0,align::total(a.0,value(a.1,N as int),a.2 as int,b.0,value(b.1,N as int),b.2 as int),
        if a.2 < b.2 { a.2 as int } else { b.2 as int },r,z),
))]
pub(crate) const fn sum<const N: usize>(
    a: (bool, [u64; N], i64),
    b: (bool, [u64; N], i64),
    r: Rounding,
    f: &Limits<'_, N>,
) -> (bool, Option<Rounded<N>>) {
    let (x, y) = if a.2 < b.2 { (b, a) } else { (a, b) };
    let most = f.p as i64 + 1;
    let (mut coeff, mut exp, mut gap) = (y.1, y.2, x.2 - y.2);
    #[cfg(verus_keep_ghost)]
    proof_decl! {
        let ghost full = gap as int;
        let ghost (big, small) = (value(x.1,N as int), value(y.1,N as int));
        math::bounded(x.1,N as int);
        math::bounded(y.1,N as int);
    }
    if gap > most {
        // A zero is the same at every exponent and needs no alignment.
        if !is_zero(&x.1) {
            coeff = jam(coeff, gap - most, f);
            exp = x.2 - most;
        }
        gap = most;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        math::bounded(coeff,N as int);
        align::shift_fits(*f,big,value(coeff,N as int),gap as int);
        if full > most && big != 0 { align::jam_small(small,f.p as int,full-most); }
    }
    let m = append(x.1, gap, f.ten);
    let zero = [0; N];
    #[cfg(verus_keep_ghost)]
    proof! { math::zeros(zero,0,N as int); cuts::units(weight(N as int)); }
    let z = combine(x.0, m, y.0, (coeff, zero), exp, r, f);
    #[cfg(verus_keep_ghost)]
    proof! { align::summed(*f,x.0,big,x.2 as int,y.0,small,y.2 as int,exp as int,r,z); }
    z
}

/// Multiply two coefficients of at most P digits and round once.
#[cfg_attr(not(debug_assertions), inline(always))]
#[cfg_attr(verus_keep_ghost, verus_spec(z =>
    requires 0 < N <= 8, fits(*f), -near::FAR <= exp <= near::FAR,
        value(a,N as int) < pow(10,f.p as nat), value(b,N as int) < pow(10,f.p as nat),
    ensures near::outcome(*f,neg,value(a,N as int)*value(b,N as int),exp as int,r,z),
))]
pub(crate) const fn multiply<const N: usize>(
    neg: bool,
    a: [u64; N],
    b: [u64; N],
    exp: i64,
    r: Rounding,
    f: &Limits<'_, N>,
) -> Option<Rounded<N>> {
    #[cfg(verus_keep_ghost)]
    proof! {
        math::bounded(a,N as int);
        math::bounded(b,N as int);
        align::product_digits(value(a,N as int),value(b,N as int),f.p as int,f.p+f.cut.len()-1);
    }
    round(neg, mul(a, b), exp, r, f)
}
