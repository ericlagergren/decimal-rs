//! Finite arithmetic for every interchange width and both encodings.
//!
//! IEEE 754 derives the precision, the exponent range and all field widths
//! from the storage size K. A [`Layout`] adds the powers of ten that fit the
//! limb count N. Every function is constant-evaluable, so that the `const_`
//! methods and the runtime methods share one path.
//!
//! None stands for a nonfinite operand or for a result next to the exponent
//! limits. The callers then use the general kernels.
//!
//! Inlining is forced only with optimization, as in [`limbs`].
#![expect(
    clippy::indexing_slicing,
    reason = "each table index is bounded by the precision, as documented at its use"
)]

use core::cmp::Ordering;

use super::{
    encoding::{declets, pack},
    narrow::split_group,
    reciprocal::split as short,
};
use crate::{
    Rounding, Status,
    limbs::{
        self, Far, Limbs, Pair, Reciprocal, Tables, accumulate, add, digits, far, increments,
        is_zero, mul_wide, pair, reciprocals, scale, split, split_far, sub, word,
    },
};

/// Parameters of one storage width, all derived from K.
pub(super) trait Layout<const N: usize> {
    /// Storage bits.
    const K: u32;
    /// Precision in digits.
    const P: usize = (9 * Self::K / 32 - 2) as usize;
    /// Exponent field, including the two bits of the combination field.
    const W: u32 = Self::K / 16 + 6;
    /// Largest adjusted exponent.
    const EMAX: i64 = 3 << (Self::K / 16 + 3);
    /// Largest biased quantum exponent.
    const TOP: i64 = 2 * Self::EMAX - 1;
    /// Negated smallest quantum exponent.
    const BIAS: i64 = Self::EMAX + Self::P as i64 - 2;
    /// Declets below the leading digit.
    const DECLETS: u32 = (Self::P as u32 - 1) / 3;
    /// Powers of ten, at least through 10^(2 P + 3).
    const TEN: &'static [Pair<N>];
    /// Reciprocals for cuts of at most P + 2 digits.
    const CUT: &'static [Reciprocal<N>];
    /// Reciprocals for cuts from [`Self::FIRST`] to 2 P - 1 digits.
    const FAR: &'static [Far<N>];
    /// Smallest cut in [`Self::FAR`], at most P.
    const FIRST: usize;
    /// One past the largest coefficient, as an immediate operand.
    const LIMIT: [u64; N] = Self::TEN[Self::P].0;
    /// Smallest coefficient with P digits.
    const DECADE: [u64; N] = Self::TEN[Self::P - 1].0;
}

/// Widths with the same limb count share the tables. The first two numbers
/// after the limb count are the smallest and the largest precision.
macro_rules! layouts {
    ($n:literal, $first:literal, $p:literal: $($name:ident $k:literal),+) => {
        const _: () = {
            const TEN: &[Pair<$n>] = <Limbs as Tables<$n>>::TEN;
            const CUT: [Reciprocal<$n>; $p + 3] = reciprocals($p);
            const FAR: [Far<$n>; 2 * $p - $first] = far($p, $first, TEN);
            $(
                impl Layout<$n> for $name {
                    const K: u32 = $k;
                    const TEN: &'static [Pair<$n>] = TEN;
                    const CUT: &'static [Reciprocal<$n>] = &CUT;
                    const FAR: &'static [Far<$n>] = &FAR;
                    const FIRST: usize = $first;
                }
                const _: () = {
                    let p = <$name as Layout<$n>>::P;
                    assert!($k % 32 == 0 && ($k as u32).div_ceil(64) == $n);
                    assert!($first <= p && p <= $p);
                    // Exponents and their pairwise sums must fit signed i64.
                    assert!(<$name as Layout<$n>>::W <= 62);
                };
            )+
        };
        $(
            #[doc = concat!("The ", stringify!($k), "-bit formats.")]
            pub(super) struct $name;
        )+
    };
}
layouts!(1, 7, 16: K32 32, K64 64);
layouts!(2, 25, 34: K96 96, K128 128);
layouts!(4, 70, 70: K256 256);

/// Tables of the 256-bit formats, for other types with coefficients of at
/// most 70 digits.
#[cfg(feature = "alloc")]
pub(crate) mod quad {
    use super::{Far, K256, Layout, Pair, Reciprocal};
    use crate::Rounding;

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
    use super::{K128, Layout, Pair, Reciprocal};
    /// Powers of ten.
    pub(crate) const TEN: &[Pair<2>] = <K128 as Layout<2>>::TEN;
    /// Reciprocals for cuts of at most 36 digits.
    pub(crate) const CUT: &[Reciprocal<2>] = <K128 as Layout<2>>::CUT;
}

/// An operand word and whether it uses the DPD encoding.
pub(super) type Tagged<const N: usize> = ([u64; N], bool);

/// A decoded finite number.
#[derive(Clone, Copy)]
struct Finite<const N: usize> {
    /// Sign, including on zeros.
    neg: bool,
    /// Exponent above Etiny.
    exp: i64,
    /// At most P digits.
    coeff: [u64; N],
}

/// Read up to 64 bits at any offset.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn field<const N: usize>(a: &[u64; N], at: u32) -> u64 {
    let (i, s) = ((at / 64) as usize, at % 64);
    let high = if i + 1 < N { a[i + 1] } else { 0 };
    (a[i] >> s) | ((high << 1) << (63 - s))
}

/// Merge bits into zeros at any offset.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn place<const N: usize>(a: &mut [u64; N], at: u32, x: u64) {
    let (i, s) = ((at / 64) as usize, at % 64);
    a[i] |= x << s;
    if i + 1 < N {
        a[i + 1] |= (x >> 1) >> (63 - s);
    }
}

/// Return the low n bits and clear every higher bit.
#[inline(always)]
const fn low_bits<const N: usize>(mut a: [u64; N], n: u32) -> [u64; N] {
    let j = (n / 64) as usize;
    a[j] &= (1u64 << (n % 64)) - 1;
    let mut i = j + 1;
    while i < N {
        a[i] = 0;
        i += 1;
    }
    a
}

// With large DPD tables, inlining every decode and encode into unoptimized
// division can exhaust a 128 KiB stack. Keep release inlining for both.
/// Decode a finite number, treating a noncanonical coefficient as zero.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn decode<T: Layout<N>, const N: usize>((bits, dpd): Tagged<N>) -> Option<Finite<N>> {
    let sign = (T::K - 1) % 64;
    let high = bits[N - 1];
    let comb = (high >> (sign - 5)) & 31;
    if comb >= 30 {
        return None;
    }
    let neg = (high >> sign) & 1 != 0;
    if dpd {
        let (top, lead) = if comb >= 24 {
            ((comb >> 1) & 3, 8 | (comb & 1))
        } else {
            (comb >> 3, comb & 7)
        };
        // The leading digit joins the highest group of at most five
        // declets. Six declets hold 18 digits in every other group.
        let groups = T::DECLETS / 6;
        let first = T::DECLETS % 6 * 10;
        let mut coeff = word(declets(lead, field(&bits, groups * 60), first));
        let mut i = groups;
        while i > 0 {
            i -= 1;
            let low = declets(0, field(&bits, i * 60), 60);
            coeff = scale(coeff, 1_000_000_000_000_000_000, low).0;
        }
        let tail = T::W - 2;
        let exp = top << tail | field(&bits, T::DECLETS * 10) & ((1 << tail) - 1);
        return Some(Finite {
            neg,
            exp: exp as i64,
            coeff,
        });
    }
    // Use an absolute bit offset. For BID416 the exponent starts at bit 383.
    let c = T::K - 1 - T::W;
    let (exp, mut coeff) = if comb >= 24 {
        let mut m = low_bits(bits, c - 2);
        place(&mut m, c, 1);
        (field(&bits, c - 2), m)
    } else {
        (field(&bits, c), low_bits(bits, c))
    };
    let exp = exp & ((1u64 << T::W) - 1);
    // With one limb the short form is always canonical.
    if (N > 1 || comb >= 24) && !sub(coeff, T::LIMIT, false).1 {
        coeff = [0; N];
    }
    Some(Finite {
        neg,
        exp: exp as i64,
        coeff,
    })
}

/// Write the declets of the low 54 digits of high × 10^36 + low, where both
/// are below 10^36. Return the digits above them.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn place_groups<const N: usize>(z: &mut [u64; N], high: u128, low: u128) -> u64 {
    let (b, a) = split_group(low);
    let (d, c) = split_group(high);
    place(z, 0, pack(a, 60).1);
    place(z, 60, pack(b as u64, 60).1);
    place(z, 120, pack(c, 60).1);
    d as u64
}

/// Encode a number that already fits the format.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn encode<T: Layout<N>, const N: usize>(x: Finite<N>, dpd: bool) -> [u64; N] {
    let sign = (T::K - 1) % 64;
    let s = (x.neg as u64) << sign;
    let e = x.exp as u64;
    if dpd {
        let (mut z, mut rest, mut i) = ([0; N], x.coeff, 0);
        if N == 4 && T::DECLETS / 6 == 3 {
            // Four groups fit two native integers of 36 digits.
            let (high, low) = split((rest, [0; N]), &T::CUT[36]);
            rest = word(place_groups(&mut z, pair(high), pair(low)));
            i = 3;
        }
        while i < T::DECLETS / 6 {
            let low;
            if N == 2 {
                // The quotient is below 10^16, which takes one multiply.
                let (q, x) = short(rest[0] as u128 | (rest[1] as u128) << 64, 18);
                (rest, low) = (word(q), x);
            } else {
                let (q, x) = split((rest, [0; N]), &T::CUT[18]);
                (rest, low) = (q, x[0]);
            }
            place(&mut z, i * 60, pack(low, 60).1);
            i += 1;
        }
        let (lead, first) = pack(rest[0], T::DECLETS % 6 * 10);
        place(&mut z, i * 60, first);
        let tail = T::W - 2;
        place(&mut z, T::DECLETS * 10, e & ((1 << tail) - 1));
        let top = e >> tail;
        let comb = if lead >= 8 {
            24 | top << 1 | lead & 1
        } else {
            top << 3 | lead
        };
        z[N - 1] |= s | comb << (sign - 5);
        return z;
    }
    let c = T::K - 1 - T::W;
    let mut z = x.coeff;
    if field(&z, c) == 0 {
        place(&mut z, c, e);
    } else {
        z = low_bits(z, c - 2);
        place(&mut z, c - 2, e);
        z[N - 1] |= 3 << (sign - 2);
    }
    z[N - 1] |= s;
    z
}

/// The exact rounded exponent exceeds the highest representable quantum.
#[cold]
const fn overflow<T: Layout<N>, const N: usize>(
    neg: bool,
    r: Rounding,
    dpd: bool,
) -> ([u64; N], Status) {
    let z = if r.increment(neg, 9, Ordering::Greater) {
        let mut z = [0u64; N];
        place(&mut z, T::K - 6, 30 | ((neg as u64) << 5));
        z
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
    if is_zero(&m.1) && sub(m.0, T::LIMIT, false).1 {
        // A short coefficient can be subnormal below exponent P - 1. The
        // exponent of an exact product can be below Etiny.
        if exp > T::TOP || exp < 0 {
            return None;
        }
        let x = Finite {
            neg,
            exp,
            coeff: m.0,
        };
        // The smallest normal coefficient at this quantum is 10^(P - 1 - exp).
        let flags = if exp < T::P as i64 - 1
            && !is_zero(&m.0)
            && sub(m.0, T::TEN[T::P - 1 - exp as usize].0, false).1
        {
            Status::SUBNORMAL
        } else {
            Status::EMPTY
        };
        return Some((encode::<T, N>(x, dpd), flags));
    }
    // At most P + 2 digits are dropped. A full coefficient is normal at
    // every exponent. At TOP only a carry can still cause overflow.
    let cut = digits(m, T::TEN) - T::P;
    let mut exp = exp + cut as i64;
    if exp > T::TOP {
        return Some(overflow::<T, N>(neg, r, dpd));
    }
    if exp < 0 {
        return None;
    }
    let t = &T::CUT[cut];
    let (mut q, rem) = split(m, t);
    let mut flags = Status::ROUNDED;
    if !is_zero(&rem) {
        flags = Status(Status::ROUNDED.0 | Status::INEXACT.0);
        let (gap, below) = sub(limbs::double(rem, false).0, t.divisor, false);
        let tie = is_zero(&gap);
        q = add(q, [0; N], increments(neg, &q, below, tie, r)).0;
        if is_zero(&sub(q, T::LIMIT, false).0) {
            q = T::DECADE;
            exp += 1;
            if exp > T::TOP {
                return Some(overflow::<T, N>(neg, r, dpd));
            }
        }
    }
    let x = Finite { neg, exp, coeff: q };
    Some((encode::<T, N>(x, dpd), flags))
}

/// Align the operand with the smaller exponent to at most P + 1 places
/// below the other. A nonzero tail moves the last digit off 0 and 5, so
/// that it neither looks exact nor completes a tie. At least the last
/// digit is dropped whenever the tail was cut.
#[cold]
#[inline(never)]
const fn jam<T: Layout<N>, const N: usize>(x: Finite<N>, places: i64) -> Finite<N> {
    let exp = x.exp + places;
    if places > T::P as i64 {
        // Below a tenth of a unit.
        let coeff = word(!is_zero(&x.coeff) as u64);
        return Finite { coeff, exp, ..x };
    }
    let (q, rem) = split((x.coeff, [0; N]), &T::CUT[places as usize]);
    let sticky = !is_zero(&rem) && matches!(limbs::last_digit(&q), 0 | 5);
    let coeff = add(q, [0; N], sticky).0;
    Finite { coeff, exp, ..x }
}

/// Append at most P + 1 zeros. One word holds the usual power.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn shift<T: Layout<N>, const N: usize>(coeff: [u64; N], places: i64) -> Pair<N> {
    if N == 1 || places <= 19 {
        let (lo, c) = scale(coeff, limbs::TEN[places as usize], 0);
        (lo, word(c))
    } else {
        limbs::mul(coeff, T::TEN[places as usize].0)
    }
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
    let (Some(a), Some(mut b)) = (decode::<T, N>(a), decode::<T, N>(b)) else {
        return None;
    };
    b.neg ^= subtract;
    let (x, mut y) = if a.exp < b.exp { (b, a) } else { (a, b) };
    let mut gap = x.exp - y.exp;
    let most = T::P as i64 + 1;
    if gap > most {
        // A zero is the same at every exponent and needs no alignment.
        if !is_zero(&x.coeff) {
            y = jam::<T, N>(y, gap - most);
        }
        gap = most;
    }
    let m = shift::<T, N>(x.coeff, gap);
    let y = Exact {
        neg: y.neg,
        exp: y.exp,
        m: (y.coeff, [0; N]),
    };
    combine::<T, N>(x.neg, m, y, r, dpd)
}

/// Add y to a magnitude with the same exponent and round once.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn combine<T: Layout<N>, const N: usize>(
    neg: bool,
    m: Pair<N>,
    y: Exact<N>,
    r: Rounding,
    dpd: bool,
) -> Option<([u64; N], Status)> {
    let (lo, hi, negative) = accumulate(m, y.m, neg != y.neg);
    let neg = if neg != y.neg && is_zero(&lo) && is_zero(&hi) {
        // Exact cancellation is negative only when rounding down.
        matches!(r, Rounding::Floor)
    } else {
        neg != negative
    };
    round::<T, N>(neg, (lo, hi), y.exp, r, dpd)
}

/// Multiply, rounding once. The first operand selects the encoding.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn product<T: Layout<N>, const N: usize>(
    a: Tagged<N>,
    b: Tagged<N>,
    r: Rounding,
) -> Option<([u64; N], Status)> {
    let dpd = a.1;
    let (Some(a), Some(b)) = (decode::<T, N>(a), decode::<T, N>(b)) else {
        return None;
    };
    let exp = a.exp + b.exp - T::BIAS;
    if exp < 0 {
        return None;
    }
    let m = limbs::mul(a.coeff, b.coeff);
    round::<T, N>(a.neg != b.neg, m, exp, r, dpd)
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
    let (Some(a), Some(b)) = (decode::<T, N>(a), decode::<T, N>(b)) else {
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

/// Drop the last places of an exact number, keeping a nonzero tail as in
/// [`jam`].
#[inline(never)]
const fn crop<T: Layout<N>, const N: usize>(y: Exact<N>, places: i64) -> Exact<N> {
    let (p, exp) = (T::P as i64, y.exp + places);
    let short = is_zero(&y.m.1) && sub(y.m.0, T::LIMIT, false).1;
    let (m, exact) = if short && places <= p {
        let (q, rem) = split(y.m, &T::CUT[places as usize]);
        ((q, [0; N]), is_zero(&rem))
    } else if short || places >= 2 * p {
        (([0; N], [0; N]), is_zero(&y.m.0) && is_zero(&y.m.1))
    } else if places >= p {
        let k = places as usize;
        let (q, rem) = split_far(y.m, &T::FAR[k - T::FIRST], &T::TEN[k]);
        ((q, [0; N]), is_zero(&rem.0) && is_zero(&rem.1))
    } else {
        // Cut the lower P digits, then append the rest above them.
        let (high, low) = split_far(y.m, &T::FAR[T::P - T::FIRST], &T::TEN[T::P]);
        let (q, rem) = split(low, &T::CUT[places as usize]);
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

/// Add two exact numbers and round once. The second has at most the given
/// number of digits.
///
/// If the operand with the larger exponent has more than 2 P + 1 digits
/// once aligned, it is at least ten times the other. The sum then has more
/// than P digits after it is cut to P + 2 or more, and the tail of the
/// smaller operand is below the last of them.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn total<T: Layout<N>, const N: usize>(
    a: Exact<N>,
    b: Exact<N>,
    b_digits: i64,
    r: Rounding,
    dpd: bool,
) -> Option<([u64; N], Status)> {
    let p = T::P as i64;
    let (x, mut y, bound) = if a.exp < b.exp {
        (b, a, b_digits)
    } else {
        (a, b, 2 * p)
    };
    let mut gap = x.exp - y.exp;
    let mut m = x.m;
    if gap > 0 {
        if bound + gap > 2 * p + 1 {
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
    combine::<T, N>(x.neg, m, y, r, dpd)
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
    let (Some(m), Some(c)) = (exact::<T, N>(a, b), decode::<T, N>(c)) else {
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
    let (Some(x), Some(mut y)) = (exact::<T, N>(a, b), exact::<T, N>(c, d)) else {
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

/// Set the exponent, rounding once if it increases. None also stands for a
/// result with too many digits.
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
        let (q, below, tie) = if -gap > most {
            // Below a tenth of a unit.
            ([0; N], true, false)
        } else {
            let t = &T::CUT[-gap as usize];
            let (q, rem) = split((coeff, [0; N]), t);
            if is_zero(&rem) {
                flags = Status::ROUNDED;
            }
            let (gap, below) = sub(limbs::double(rem, false).0, t.divisor, false);
            (q, below, is_zero(&gap))
        };
        let up = matches!(flags, Status(f) if f & Status::INEXACT.0 != 0)
            && increments(x.neg, &q, below, tie, r);
        coeff = add(q, [0; N], up).0;
    }
    // A short coefficient can be subnormal below exponent P - 1.
    if exp < most - 1 && !is_zero(&coeff) {
        return None;
    }
    let z = Finite {
        neg: x.neg,
        exp,
        coeff,
    };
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
    if is_zero(&a.coeff) {
        return round::<T, N>(neg, (a.coeff, [0; N]), exp, r, dpd);
    }
    // Align the leading digits, so that the quotient has P digits after one
    // more comparison.
    let len = digits((b.coeff, [0; N]), T::TEN) as i64 - digits((a.coeff, [0; N]), T::TEN) as i64;
    let (mut x, mut y) = (a.coeff, b.coeff);
    if len > 0 {
        x = shift::<T, N>(x, len).0;
    } else if len < 0 {
        y = shift::<T, N>(y, -len).0;
    }
    let less = sub(x, y, false).1;
    let m = limbs::mul(x, limbs::select(less, T::LIMIT, T::DECADE));
    let limbs::Quotient {
        quotient: mut q,
        rem,
        divisor,
        ..
    } = limbs::divide(m, y);
    // Zeros appended to the dividend, which is never negative.
    let places = len + T::P as i64 - 1 + less as i64;
    let mut exp = exp - places;
    if is_zero(&rem) {
        let (q, zeros) = strip::<T, N>(q, places);
        return round::<T, N>(neg, (q, [0; N]), exp + zeros, r, dpd);
    }
    if exp < 0 || exp >= T::TOP {
        return None;
    }
    let (twice, carry) = limbs::double(rem, false);
    let (gap, below) = sub(twice, divisor, false);
    let (below, tie) = (below & !carry, is_zero(&gap) & !carry);
    q = add(q, [0; N], increments(neg, &q, below, tie, r)).0;
    if is_zero(&sub(q, T::LIMIT, false).0) {
        q = T::DECADE;
        exp += 1;
    }
    let flags = Status(Status::ROUNDED.0 | Status::INEXACT.0);
    let x = Finite { neg, exp, coeff: q };
    Some((encode::<T, N>(x, dpd), flags))
}

/// Remainder of truncating division, which is exact. The first operand
/// selects the encoding. None also stands for a quotient with more than P
/// digits.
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
                return exact_result::<T, N>(z, dpd);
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
    exact_result::<T, N>(z, dpd)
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
    let mut q = limbs::root(m);
    x.exp = ((unbiased - places) >> 1) + T::BIAS;
    // The remainder is at most 2 q, which fits.
    let rem = sub(m.0, limbs::mul_low(q, q), false).0;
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

/// Encode an exact result unless it can be subnormal.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn exact_result<T: Layout<N>, const N: usize>(
    x: Finite<N>,
    dpd: bool,
) -> Option<([u64; N], Status)> {
    if x.exp < T::P as i64 - 1 && !is_zero(&x.coeff) {
        return None;
    }
    Some((encode::<T, N>(x, dpd), Status::EMPTY))
}

#[cfg(test)]
mod tests {
    use std::{format, string::String, vec::Vec};

    use super::{
        Far, Finite, K32, K64, K96, K128, K256, Layout, Limbs, Ordering, Pair, Reciprocal,
        Rounding, Status, Tables, compare, compare_products, encode, far, fused, limbs, product,
        products, quantize, quotient, reciprocals, remainder, scaled, sqrt, sub, sum, total_order,
    };
    use crate::{Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256};

    /// Coefficients at ties, carries and the ends of the precision.
    fn coefficients(p: usize) -> Vec<String> {
        let nines = "9".repeat(p);
        let zeros = |n| "0".repeat(n);
        [
            "0".into(),
            "1".into(),
            "5".into(),
            "25".into(),
            format!("1{}", zeros(p - 1)),
            format!("5{}", zeros(p - 1)),
            format!("5{}1", zeros(p - 2)),
            format!("4{}", &nines[1..]),
            format!("{}8", &nines[1..]),
            format!("{}5", zeros(p - 1).replace('0', "3")),
            nines,
        ]
        .into()
    }

    /// Every kernel result must match the general code in bits and flags.
    macro_rules! matches_general {
        ($($test:ident $layout:ident $a:ident $b:ident $p:literal $emax:literal;)+) => {$(
            #[test]
            fn $test() {
                let (p, mut hits) = ($p as i64, [0; 9]);
                let mut exps: Vec<i64> = Vec::new();
                for base in [0, 1 - $emax, 2 - $emax - p, $emax + 1 - p, -$emax / 2] {
                    exps.extend([-p - 3, -p - 2, -p - 1, -p, -20, -19, -2, -1, 0, 1, 2, p + 1, p + 2]
                        .map(|d| base + d));
                }
                exps.retain(|e| (2 - $emax - p..=$emax + 1 - p).contains(e));
                let modes = [Rounding::HalfEven, Rounding::HalfUp, Rounding::Floor, Rounding::ZeroFiveUp];
                let coeffs = coefficients($p);
                let pairs = coeffs.iter().flat_map(|x| coeffs.iter().map(move |y| (x, y)));
                for (i, (x, y)) in pairs.enumerate() {
                    for (j, (d, e)) in exps.iter().flat_map(|d| exps.iter().map(move |e| (d, e))).enumerate() {
                        // Without optimization, take a sample.
                        if cfg!(debug_assertions) && (i * 5 + j) % 11 != 0 {
                            continue;
                        }
                        let sign = ["", "-"][(i + j) % 2];
                        let a: $a = format!("{sign}{x}e{d}").parse().unwrap();
                        let b: $a = format!("{y}e{e}").parse().unwrap();
                        let (c, mode, minus) = ($b::from(b), modes[(i + j / 2) % 4], j % 3 == 0);
                        macro_rules! same {
                            ($n:literal, $fast:expr, $slow:expr) => {
                                if let Some(z) = $fast {
                                    let (z, f) = $a::native(z);
                                    let (w, g) = $slow;
                                    assert_eq!((z.to_bits(), f), (w.to_bits(), g), "{a} {b} {mode:?}");
                                    hits[$n] += 1;
                                }
                            };
                        }
                        let general = c.tag_bits();
                        same!(0, sum::<$layout, _>(a.tagged(), c.tagged(), minus, mode), a.rare_sum(general, minus, mode));
                        same!(1, product::<$layout, _>(a.tagged(), c.tagged(), mode), a.rare_product(general, mode));
                        same!(6, quotient::<$layout, _>(a.tagged(), c.tagged(), mode), a.rare_quotient(general, mode));
                        same!(7, remainder::<$layout, _>(a.tagged(), c.tagged()), a.rare_remainder(general, mode));
                        let square = b.mul_round(b, mode).0;
                        for x in [a.abs(), $a::from(square)] {
                            same!(8, sqrt::<$layout, _>(x.tagged(), mode), x.rare_sqrt(mode));
                        }
                        same!(3, scaled::<$layout, _>(a.tagged(), e - d), a.rare_scaleb((e - d) as i32, mode));
                        same!(4, quantize::<$layout, _>(a.tagged(), -e, mode), a.rare_quantize(-e, mode));
                        if let Some(z) = compare::<$layout, _>(a.tagged(), c.tagged()) {
                            assert_eq!(Some(z), a.rare_compare(b), "{a} {b}");
                            hits[2] += 1;
                        }
                        // The second operand is positive, so negate both for
                        // the reversed order.
                        for (a, b) in [(a, b), (-a, -b), (a.abs(), b)] {
                            let z = total_order::<$layout, _>(a.tagged(), $b::from(b).tagged());
                            assert_eq!(z, Some(a.rare_total_order(b)), "{a} {b}");
                            hits[5] += 1;
                        }
                    }
                }
                assert!(hits.iter().all(|n| *n > if cfg!(debug_assertions) { 900 } else { 10_000 }), "{hits:?}");
            }
        )+};
    }
    matches_general! {
        decimal32 K32 Bid32 Dpd32 7 96;
        densely_packed32 K32 Dpd32 Bid32 7 96;
        decimal64 K64 Bid64 Dpd64 16 384;
        densely_packed64 K64 Dpd64 Bid64 16 384;
        decimal96 K96 Bid96 Dpd96 25 1536;
        densely_packed96 K96 Dpd96 Bid96 25 1536;
        decimal128 K128 Bid128 Dpd128 34 6144;
        densely_packed128 K128 Dpd128 Bid128 34 6144;
        decimal256 K256 Bid256 Dpd256 70 1_572_864;
        densely_packed256 K256 Dpd256 Bid256 70 1_572_864;
    }

    /// Products beside a third and a fourth operand at every distance that
    /// selects another path, with cancellation and the exponent limits.
    macro_rules! fused_matches_general {
        ($($test:ident $layout:ident $a:ident $b:ident $p:literal $emax:literal;)+) => {$(
            #[test]
            fn $test() {
                let (p, mut hits) = ($p as i64, [0; 3]);
                let modes = [Rounding::HalfEven, Rounding::HalfDown, Rounding::Floor, Rounding::ZeroFiveUp];
                let coeffs = coefficients($p);
                let gaps = [-2 * p - 2, -2 * p, -p - 2, -p, -p + 1, -1, 0, 1, p - 1, p + 1, p + 2,
                    p + 3, 2 * p - 1, 2 * p, 2 * p + 1, 2 * p + 2, 3 * p + 2];
                let bases = [0, 2 - $emax - p, 2 - $emax, $emax - 3 * p, $emax + 1 - p];
                let mut i = 0usize;
                for x in &coeffs {
                    for y in &coeffs {
                        for z in &coeffs {
                            for (gap, base) in gaps.iter().flat_map(|g| bases.iter().map(move |b| (g, b))) {
                                i += 1;
                                let sign = |n: u32| ["", "-"][i >> n & 1];
                                let e = base + gap;
                                let in_range = 2 - $emax - p..=$emax + 1 - p;
                                if !in_range.contains(&e) {
                                    continue;
                                }
                                let a: $a = format!("{}{x}e{}", sign(0), base / 2).parse().unwrap();
                                let b: $a = format!("{y}e{}", base - base / 2).parse().unwrap();
                                let c: $a = format!("{}{z}e{e}", sign(1)).parse().unwrap();
                                let d: $a = coeffs[i % coeffs.len()].parse().unwrap();
                                let (m, mode, minus) = ($b::from(b), modes[(i / 4) % 4], i % 3 == 0);
                                let [t, u, v, w] = [a.tagged(), m.tagged(), c.tagged(), d.tagged()];
                                let rest = [m.tag_bits(), c.tag_bits(), d.tag_bits()];
                                if let Some(z) = fused::<$layout, _>(t, u, v, mode) {
                                    let (z, f) = $a::native(z);
                                    let (w, g) = a.rare_fused(rest[0], rest[1], mode);
                                    assert_eq!((z.to_bits(), f), (w.to_bits(), g), "{a} * {b} + {c} {mode:?}");
                                    hits[0] += 1;
                                }
                                if let Some(z) = products::<$layout, _>([t, u, v, w], minus, mode) {
                                    let (z, f) = $a::native(z);
                                    let (w, g) = a.rare_products(rest, minus, mode);
                                    assert_eq!((z.to_bits(), f), (w.to_bits(), g), "{a} * {b}, {c} * {d} {minus} {mode:?}");
                                    hits[1] += 1;
                                }
                                let z = compare_products::<$layout, _>([t, u, v, w]);
                                assert_eq!(z, a.rare_compare_products(rest), "{a} * {b}, {c} * {d}");
                                hits[2] += 1;
                            }
                        }
                    }
                }
                assert!(hits.iter().all(|n| *n > 20_000), "{hits:?}");
            }
        )+};
    }
    fused_matches_general! {
        fused32 K32 Bid32 Dpd32 7 96;
        fused_densely_packed32 K32 Dpd32 Bid32 7 96;
        fused64 K64 Bid64 Dpd64 16 384;
        fused_densely_packed64 K64 Dpd64 Bid64 16 384;
        fused96 K96 Bid96 Dpd96 25 1536;
        fused_densely_packed96 K96 Dpd96 Bid96 25 1536;
        fused128 K128 Bid128 Dpd128 34 6144;
        fused_densely_packed128 K128 Dpd128 Bid128 34 6144;
        fused256 K256 Bid256 Dpd256 70 1_572_864;
        fused_densely_packed256 K256 Dpd256 Bid256 70 1_572_864;
    }

    // Assert that these cases stay in the limb kernel. The general
    // oracle independently selects infinity or maximum finite and flags.
    #[test]
    fn boundary_sums() {
        macro_rules! check {
            ($ty:ident, $layout:ident) => {{
                let t = $ty::MIN_POSITIVE_SUBNORMAL;
                let n = $ty::MIN_POSITIVE;
                let top = $ty::MAX;
                let ulp: $ty = format!("1e{}", $layout::TOP - $layout::BIAS)
                    .parse()
                    .unwrap();
                let half: $ty = format!("5e{}", $layout::TOP - $layout::BIAS - 1)
                    .parse()
                    .unwrap();
                for (a, b) in [
                    (t, t),
                    (n, -t),
                    (n, t),
                    (t, -t),
                    (top, top),
                    (top, ulp),
                    (top, half),
                    (top, -half),
                ] {
                    for r in [
                        Rounding::HalfEven,
                        Rounding::HalfUp,
                        Rounding::HalfDown,
                        Rounding::Floor,
                        Rounding::Ceiling,
                        Rounding::Up,
                        Rounding::Down,
                        Rounding::ZeroFiveUp,
                    ] {
                        for (x, y) in [(a, b), (-a, -b)] {
                            let got = sum::<$layout, _>(x.tagged(), y.tagged(), false, r).unwrap();
                            let (z, f) = $ty::native(got);
                            let (w, g) = x.rare_sum(y.tag_bits(), false, r);
                            assert_eq!((z.to_bits(), f), (w.to_bits(), g), "{x} + {y} {r:?}");
                        }
                    }
                }
            }};
        }
        check!(Bid32, K32);
        check!(Dpd32, K32);
        check!(Bid64, K64);
        check!(Dpd64, K64);
        check!(Bid96, K96);
        check!(Dpd96, K96);
        check!(Bid128, K128);
        check!(Dpd128, K128);
        check!(Bid256, K256);
        check!(Dpd256, K256);
    }

    // Building 144 reciprocals of 512 bits exceeds the lint's step count.
    #[allow(long_running_const_eval)]
    mod wide {
        use super::{Far, Layout, Limbs, Pair, Reciprocal, Tables, far, reciprocals};
        crate::limbs::tables!(8, 309, 155);
        layouts!(8, 142, 142: K512 512);
    }
    use wide::K512;
    crate::limbs::tables!(3, 116, 58);
    layouts!(3, 43, 52: K160 160, K192 192);

    /// Give an operation its own stack frame. Without optimization a frame
    /// that inlines all of them exceeds the stack of a test thread.
    #[inline(never)]
    fn apart<R>(f: impl FnOnce() -> R) -> R {
        f()
    }

    /// The layouts that no public type uses yet follow the same rules.
    fn unused_width<T: Layout<N>, const N: usize>() {
        let one = |exp: i64, coeff: [u64; N]| Finite::<N> {
            neg: false,
            exp: exp + T::BIAS,
            coeff,
        };
        for dpd in [false, true] {
            let word = |x| (encode::<T, N>(x, dpd), dpd);
            let most = sub(T::LIMIT, limbs::word(1), false).0;
            // (10^P - 1)² = 10^2P - 2 × 10^P + 1 rounds to 99…98 × 10^P.
            let (z, f) = apart(|| {
                apart(|| {
                    product::<T, N>(word(one(0, most)), word(one(0, most)), Rounding::HalfEven)
                })
            })
            .unwrap();
            assert_eq!(
                z,
                word(one(T::P as i64, sub(most, limbs::word(1), false).0)).0
            );
            assert!(f.contains(Status::INEXACT));
            // 99…9 + 0.5 is a tie that carries into the next decade.
            let half = word(one(-1, limbs::word(5)));
            let (z, _) =
                apart(|| sum::<T, N>(word(one(0, most)), half, false, Rounding::HalfEven)).unwrap();
            assert_eq!(z, word(one(1, T::DECADE)).0);
            // Only the exact square leaves its last digit: (10^P - 1)² minus
            // (10^P - 2) × 10^P is one.
            let next = word(one(T::P as i64, sub(most, limbs::word(1), false).0));
            let [a, b] = [word(one(0, most)), word(one(0, limbs::word(1)))];
            let (z, f) =
                apart(|| products::<T, N>([a, a, next, b], true, Rounding::HalfEven)).unwrap();
            assert_eq!((z, f), (b.0, Status::EMPTY));
            assert_eq!(
                apart(|| compare_products::<T, N>([a, a, next, b])),
                Some(Ordering::Greater)
            );
            // A distant product breaks the tie of an exact half, or moves a
            // power of ten into the decade below.
            let tiny = one(-3 * T::P as i64, limbs::word(5));
            let tiny = word(tiny);
            let big = word(one(0, T::DECADE));
            let minus = word(Finite {
                neg: true,
                ..one(0, limbs::word(1))
            });
            let (z, _) = apart(|| fused::<T, N>(tiny, minus, big, Rounding::Down)).unwrap();
            assert_eq!(z, word(one(-1, most)).0);
            let (z, _) = apart(|| fused::<T, N>(tiny, b, big, Rounding::Up)).unwrap();
            assert_eq!(
                z,
                word(one(0, limbs::add(T::DECADE, limbs::word(1), false).0)).0
            );
            // 1 / 8 loses its zeros, and three times 1 / 3 is all nines.
            let digit = |n| word(one(0, limbs::word(n)));
            assert_eq!(
                apart(|| quotient::<T, N>(a, a, Rounding::Up)),
                Some((b.0, Status::EMPTY))
            );
            assert_eq!(
                apart(|| quotient::<T, N>(b, digit(8), Rounding::Up)),
                Some((word(one(-3, limbs::word(125))).0, Status::EMPTY))
            );
            let (z, f) = apart(|| quotient::<T, N>(b, digit(3), Rounding::Down)).unwrap();
            assert!(f.contains(Status::INEXACT));
            assert_eq!(
                apart(|| product::<T, N>((z, dpd), digit(3), Rounding::Up)),
                Some((word(one(-(T::P as i64), most)).0, Status::EMPTY))
            );
            // A short square, both neighbors of the root of two, and an odd
            // exponent, which is halved downward.
            let ten = word(one(-1, limbs::word(10)));
            assert_eq!(
                apart(|| sqrt::<T, N>(digit(144), Rounding::Up)),
                Some((digit(12).0, Status::EMPTY))
            );
            for (mode, order) in [
                (Rounding::Down, Ordering::Less),
                (Rounding::Up, Ordering::Greater),
            ] {
                let (z, f) = apart(|| sqrt::<T, N>(digit(2), mode)).unwrap();
                assert!(f.contains(Status::INEXACT));
                let z = (z, dpd);
                assert_eq!(
                    apart(|| compare_products::<T, N>([z, z, digit(2), b])),
                    Some(order)
                );
            }
            assert_eq!(
                apart(|| sqrt::<T, N>(ten, Rounding::Up)),
                Some((ten.0, Status::EMPTY))
            );
            assert_eq!(apart(|| sqrt::<T, N>(minus, Rounding::Up)), None);
            // 10^P leaves one when divided by 10^P - 1.
            let power = word(one(1, T::DECADE));
            assert_eq!(
                apart(|| remainder::<T, N>(power, a)),
                Some((b.0, Status::EMPTY))
            );
            // Rounding the first digit away, and the order of 1.0 and 1.
            let ten = word(one(-1, limbs::word(10)));
            let (z, f) = apart(|| quantize::<T, N>(half, 0, Rounding::HalfUp)).unwrap();
            assert_eq!(z, b.0);
            assert!(f.contains(Status::INEXACT));
            assert_eq!(
                apart(|| quantize::<T, N>(ten, 0, Rounding::Down)),
                Some((b.0, Status::ROUNDED))
            );
            assert_eq!(apart(|| quantize::<T, N>(a, 1, Rounding::Down)), None);
            assert_eq!(apart(|| total_order::<T, N>(ten, b)), Some(Ordering::Less));
            assert_eq!(
                apart(|| total_order::<T, N>(a, ten)),
                Some(Ordering::Greater)
            );
            assert_eq!(
                apart(|| scaled::<T, N>(ten, 1)),
                Some((word(one(0, limbs::word(10))).0, Status::EMPTY))
            );
            // Exact cancellation, and a distant tail below one unit.
            let (z, f) = apart(|| {
                apart(|| {
                    sum::<T, N>(
                        word(one(3, most)),
                        word(one(3, most)),
                        true,
                        Rounding::HalfEven,
                    )
                })
            })
            .unwrap();
            assert_eq!((z, f), (word(one(3, [0; N])).0, Status::EMPTY));
            let far = word(one(-200, limbs::word(7)));
            let (z, _) =
                apart(|| sum::<T, N>(word(one(0, most)), far, false, Rounding::Ceiling)).unwrap();
            assert_eq!(z, word(one(1, T::DECADE)).0);
            assert_eq!(
                apart(|| compare::<T, N>(word(one(0, most)), far)),
                Some(Ordering::Greater)
            );
        }
    }

    #[test]
    fn unused_widths() {
        assert_eq!((K512::P, K512::W, K512::EMAX), (142, 38, 3 << 35i64));
        assert_eq!((K160::P, K192::P), (43, 52));
        unused_width::<K160, 3>();
        unused_width::<K192, 3>();
        unused_width::<K512, 8>();
    }
}

#[cfg(test)]
#[allow(long_running_const_eval)]
mod boundary_width {
    use super::{
        Far, Finite, Layout, Limbs, Pair, Reciprocal, Tables, decode, encode, far, limbs,
        reciprocals,
    };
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
