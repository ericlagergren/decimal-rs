//! Both interchange encodings, for every storage width and every bit pattern.
//!
//! [`decode`] and [`encode`] handle the finite numbers of the limb kernel,
//! [`class`] and [`payload`] its special values. The carriers [`Decoded`] and
//! [`Fields`] hold both.
//!
//! BID and DPD share the sign and the combination field, whose five bits
//! 11110 mark an infinity and 11111 a NaN. The next bit then marks a
//! signaling NaN. Finite numbers differ in how the exponent and the leading
//! bits of the coefficient share the combination field.
//!
//! Every function is constant-evaluable. Inlining is forced only with
//! optimization, as in [`limbs`].
//!
//! [`limbs`]: crate::limbs
#![expect(
    clippy::indexing_slicing,
    reason = "each index is bounded by the limb count or by a table size, as documented at its use"
)]

use super::{
    Bits256, Decoded, Fields,
    kernel::{K256, Layout},
    narrow::split_group,
    reciprocal::split as short,
};
use crate::{
    Kind,
    dpd::{DECODE, ENCODE},
    limbs::{pair, scale, split, sub, unpair, word},
};

/// An operand word and whether it uses the DPD encoding.
pub(super) type Tagged<const N: usize> = ([u64; N], bool);

/// A decoded finite number.
#[derive(Clone, Copy)]
pub(super) struct Finite<const N: usize> {
    /// Sign, including on zeros.
    pub(super) neg: bool,
    /// Exponent above Etiny.
    pub(super) exp: i64,
    /// At most P digits.
    pub(super) coeff: [u64; N],
}

/// Read up to 64 bits at any offset.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn field<const N: usize>(a: &[u64; N], at: u32) -> u64 {
    let (i, s) = ((at / 64) as usize, at % 64);
    let high = if i + 1 < N { a[i + 1] } else { 0 };
    (a[i] >> s) | ((high << 1) << (63 - s))
}

/// Merge bits into zeros at any offset.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn place<const N: usize>(a: &mut [u64; N], at: u32, x: u64) {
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

/// Whether the first number is smaller. Two limbs compare as one integer.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn below<const N: usize>(a: &[u64; N], b: &[u64; N]) -> bool {
    match N {
        1 => a[0] < b[0],
        2 => pair(*a) < pair(*b),
        _ => sub(*a, *b, false).1,
    }
}

/// Return the leading digit and a group of at most six declets.
#[inline(always)]
const fn to_declets(mut m: u64, bits: u32) -> (u64, u64) {
    let mut shift = 0;
    let mut word = 0;
    while shift < bits {
        // The remainder modulo 1000 indexes 1000 entries.
        let declet = ENCODE[(m % 1000) as usize];
        word |= (declet as u64) << shift;
        m /= 1000;
        shift += 10;
    }
    (m, word)
}

/// Preserve all 24 redundant declets by deriving both tables from DECODE.
#[cfg(feature = "large-dpd-tables")]
const fn weighted(scale: u32) -> [u32; 1024] {
    let mut table = [0; 1024];
    let mut i = 0;
    while i < table.len() {
        table[i] = DECODE[i] as u32 * scale;
        i += 1;
    }
    table
}

/// Decode a six- or nine-digit group using independent lookups. A full
/// group is at most 999_999_999, so the sum fits in u32.
#[cfg(feature = "large-dpd-tables")]
#[inline(always)]
const fn group(word: u64, three: bool) -> u64 {
    const THOUSANDS: [u32; 1024] = weighted(1_000);
    const MILLIONS: [u32; 1024] = weighted(1_000_000);
    let a = DECODE[(word & 1023) as usize] as u32;
    let b = THOUSANDS[((word >> 10) & 1023) as usize];
    let c = if three {
        MILLIONS[((word >> 20) & 1023) as usize]
    } else {
        0
    };
    (a + b + c) as u64
}

/// Append at most six declets to leading digits. Masking ignores adjacent
/// fields and the table accepts all 24 redundant declet patterns.
#[inline(always)]
const fn declets(mut lead: u64, word: u64, mut bits: u32) -> u64 {
    #[cfg(feature = "large-dpd-tables")]
    if bits > 20 {
        // Five declets follow a leading digit. Six declets fill a group
        // below other digits, where the initial value is always zero.
        let hi = group(word >> 30, bits == 60);
        return lead * 1_000_000_000_000_000 + hi * 1_000_000_000 + group(word, true);
    }
    while bits != 0 {
        bits -= 10;
        // A ten-bit declet indexes 1024 entries.
        lead = lead * 1000 + DECODE[((word >> bits) & 1023) as usize] as u64;
    }
    lead
}

/// Read every declet of a word below a leading digit.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn read_declets<T: Layout<N>, const N: usize>(bits: &[u64; N], lead: u64) -> [u64; N] {
    // The leading digit joins the highest group of at most five
    // declets. Six declets hold 18 digits in every other group.
    let groups = T::DECLETS / 6;
    let first = T::DECLETS % 6 * 10;
    let mut coeff = word(declets(lead, field(bits, groups * 60), first));
    let mut i = groups;
    while i > 0 {
        i -= 1;
        let low = declets(0, field(bits, i * 60), 60);
        coeff = scale(coeff, 1_000_000_000_000_000_000, low).0;
    }
    coeff
}

/// Write the declets of the low 54 digits of high × 10^36 + low, where both
/// are below 10^36. Return the digits above them.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn place_groups<const N: usize>(z: &mut [u64; N], high: u128, low: u128) -> u64 {
    let (b, a) = split_group(low);
    let (d, c) = split_group(high);
    place(z, 0, to_declets(a, 60).1);
    place(z, 60, to_declets(b as u64, 60).1);
    place(z, 120, to_declets(c, 60).1);
    d as u64
}

/// Write every declet of a word. Return the digit above them.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn write_declets<T: Layout<N>, const N: usize>(coeff: [u64; N]) -> ([u64; N], u64) {
    let (mut z, mut rest, mut i) = ([0; N], coeff, 0);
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
            let (q, x) = short(pair(rest), 18);
            (rest, low) = (word(q), x);
        } else {
            let (q, x) = split((rest, [0; N]), &T::CUT[18]);
            (rest, low) = (q, x[0]);
        }
        place(&mut z, i * 60, to_declets(low, 60).1);
        i += 1;
    }
    let (lead, first) = to_declets(rest[0], T::DECLETS % 6 * 10);
    place(&mut z, i * 60, first);
    (z, lead)
}

// With large DPD tables, inlining every decode and encode into unoptimized
// division can exhaust a 128 KiB stack. Keep release inlining for both.
/// Read the biased exponent and the coefficient of a finite DPD number or
/// the payload of a NaN, given the combination field. The exponent of a NaN
/// has no meaning.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn read_dpd<T: Layout<N>, const N: usize>(
    bits: &[u64; N],
    comb: u64,
    nan: bool,
) -> (i64, [u64; N]) {
    let top = if comb >= 24 {
        (comb >> 1) & 3
    } else {
        comb >> 3
    };
    let lead = if nan {
        0
    } else if comb >= 24 {
        8 | (comb & 1)
    } else {
        comb & 7
    };
    let coeff = read_declets::<T, N>(bits, lead);
    let tail = T::W - 2;
    let exp = top << tail | field(bits, T::DECLETS * 10) & ((1 << tail) - 1);
    (exp as i64, coeff)
}

/// Read the biased exponent and the coefficient of a finite BID number,
/// given the combination field. The coefficient can exceed P digits.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn read_bid<T: Layout<N>, const N: usize>(bits: [u64; N], comb: u64) -> (i64, [u64; N]) {
    // Use an absolute bit offset. For BID416 the exponent starts at bit 383.
    let c = T::K - 1 - T::W;
    let (exp, coeff) = if comb >= 24 {
        let mut m = low_bits(bits, c - 2);
        place(&mut m, c, 1);
        (field(&bits, c - 2), m)
    } else {
        (field(&bits, c), low_bits(bits, c))
    };
    let exp = exp & ((1u64 << T::W) - 1);
    (exp as i64, coeff)
}

/// Read the payload of a BID NaN. It takes the same bits as the declets, and
/// one with P digits or more stands for zero.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn read_payload<T: Layout<N>, const N: usize>(bits: [u64; N]) -> [u64; N] {
    let m = low_bits(bits, T::DECLETS * 10);
    if below(&m, &T::DECADE) { m } else { [0; N] }
}

/// The sign and the class of every bit pattern.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn class<T: Layout<N>, const N: usize>(bits: &[u64; N]) -> (bool, Kind) {
    let sign = (T::K - 1) % 64;
    let high = bits[N - 1];
    let kind = match (high >> (sign - 6)) & 63 {
        63 => Kind::Signaling,
        62 => Kind::Quiet,
        60 | 61 => Kind::Infinite,
        _ => Kind::Finite,
    };
    ((high >> sign) & 1 != 0, kind)
}

/// Read the payload of a NaN, ignoring reserved bits. Inline, the word can stay
/// in registers. A call passes it in memory, where it is stored in limbs and
/// loaded as one vector, which has to wait for the stores.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn payload<T: Layout<N>, const N: usize>((bits, dpd): Tagged<N>) -> [u64; N] {
    if dpd {
        read_declets::<T, N>(&bits, 0)
    } else {
        read_payload::<T, N>(bits)
    }
}

/// Decode a finite number, treating a noncanonical coefficient as zero.
/// None stands for an infinity or a NaN.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn decode<T: Layout<N>, const N: usize>(
    (bits, dpd): Tagged<N>,
) -> Option<Finite<N>> {
    let sign = (T::K - 1) % 64;
    let high = bits[N - 1];
    let comb = (high >> (sign - 5)) & 31;
    if comb >= 30 {
        return None;
    }
    let neg = (high >> sign) & 1 != 0;
    if dpd {
        let (exp, coeff) = read_dpd::<T, N>(&bits, comb, false);
        return Some(Finite { neg, exp, coeff });
    }
    let (exp, mut coeff) = read_bid::<T, N>(bits, comb);
    // If 10^P needs more than c bits, every unsteered coefficient is
    // canonical. Otherwise a canonical result never needs steering.
    let c = T::K - 1 - T::W;
    if (field(&T::LIMIT, c) == 0 || comb >= 24) && !sub(coeff, T::LIMIT, false).1 {
        coeff = [0; N];
    }
    Some(Finite { neg, exp, coeff })
}

/// Decode every bit pattern into the fields of a carrier. Convert the
/// coefficient or payload as given. Ignore reserved bits and treat
/// noncanonical digits as zero.
///
/// Each class has its own return. If they shared one, the zeros of an
/// infinity would be stored in pieces, and callers that load the coefficient
/// as one vector would have to wait for them.
macro_rules! unpack {
    ($layout:ty, $n:expr, $a:expr, |$m:ident| $coeff:expr) => {{
        let (bits, dpd): Tagged<{ $n }> = $a;
        let sign = (<$layout>::K - 1) % 64;
        let high = bits[$n - 1];
        let comb = (high >> (sign - 5)) & 31;
        let neg = (high >> sign) & 1 != 0;
        if comb == 30 {
            let $m = [0; $n];
            return Self {
                neg,
                kind: Kind::Infinite,
                exp: 0,
                coeff: $coeff,
            };
        }
        let nan = comb == 31;
        let (exp, $m) = if dpd {
            read_dpd::<$layout, _>(&bits, comb, nan)
        } else if nan {
            (0, read_payload::<$layout, _>(bits))
        } else {
            let (exp, m) = read_bid::<$layout, _>(bits, comb);
            // With one limb the short form is always canonical.
            let valid = $n == 1 && comb < 24 || below(&m, &<$layout>::LIMIT);
            (exp, if valid { m } else { [0; _] })
        };
        if nan {
            return Self {
                neg,
                kind: if (high >> (sign - 6)) & 1 != 0 {
                    Kind::Signaling
                } else {
                    Kind::Quiet
                },
                exp: 0,
                coeff: $coeff,
            };
        }
        Self {
            neg,
            kind: Kind::Finite,
            exp: exp - <$layout>::BIAS,
            coeff: $coeff,
        }
    }};
}

/// Encode a finite number that already fits the format or a NaN with at most
/// P - 1 digits. The class of a NaN is its combination field followed by the
/// signaling bit. The class of a finite number is zero.
#[cfg_attr(not(debug_assertions), inline(always))]
const fn write<T: Layout<N>, const N: usize>(x: Finite<N>, class: u64, dpd: bool) -> [u64; N] {
    let sign = (T::K - 1) % 64;
    let s = (x.neg as u64) << sign;
    let e = x.exp as u64;
    if dpd {
        let (mut z, lead) = write_declets::<T, N>(x.coeff);
        if class != 0 {
            z[N - 1] |= s | class << (sign - 6);
            return z;
        }
        let tail = T::W - 2;
        place(&mut z, T::DECLETS * 10, e & ((1 << tail) - 1));
        let top = e >> tail;
        // Small leading digits use three bits. For 8 or 9 the prefix 11 frees
        // two positions for the exponent and leaves one bit for the digit.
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
    if class != 0 {
        z[N - 1] |= class << (sign - 6);
    } else if field(&T::LIMIT, c) == 0 || field(&z, c) == 0 {
        place(&mut z, c, e);
    } else {
        // The steering bits 11 move the exponent down by two bits. The
        // coefficient then has an implicit prefix 100.
        z = low_bits(z, c - 2);
        place(&mut z, c - 2, e);
        z[N - 1] |= 3 << (sign - 2);
    }
    z[N - 1] |= s;
    z
}

/// Encode a number that already fits the format.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn encode<T: Layout<N>, const N: usize>(x: Finite<N>, dpd: bool) -> [u64; N] {
    write::<T, N>(x, 0, dpd)
}

/// Encode an infinity.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn infinity<T: Layout<N>, const N: usize>(neg: bool) -> [u64; N] {
    let mut z = [0; N];
    place(&mut z, T::K - 6, 30 | (neg as u64) << 5);
    z
}

/// Encode a quiet NaN without a payload, which is the same in both encodings.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn nan<T: Layout<N>, const N: usize>() -> [u64; N] {
    let mut z = [0; N];
    place(&mut z, T::K - 6, 31);
    z
}

/// Encode a value of any kind that already fits the format. The coefficient
/// of a NaN is its payload of at most P - 1 digits.
#[cfg_attr(not(debug_assertions), inline(always))]
pub(super) const fn pack<T: Layout<N>, const N: usize>(
    x: Finite<N>,
    kind: Kind,
    dpd: bool,
) -> [u64; N] {
    // A separate first test lets callers skip the reduction of a payload.
    if matches!(kind, Kind::Infinite) {
        return infinity::<T, N>(x.neg);
    }
    let class = if matches!(kind, Kind::Finite) {
        0
    } else {
        62 | matches!(kind, Kind::Signaling) as u64
    };
    write::<T, N>(x, class, dpd)
}

impl Decoded {
    /// Decode every bit pattern of at most two limbs.
    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) const fn unpack<T: Layout<N>, const N: usize>(a: Tagged<N>) -> Self {
        unpack!(T, N, a, |m| if N == 1 { m[0] as u128 } else { pair(m) })
    }

    /// Encode any value that already fits a format of at most two limbs.
    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) const fn pack<T: Layout<N>, const N: usize>(self, dpd: bool) -> [u64; N] {
        let x = Finite {
            neg: self.neg,
            exp: self.exp + T::BIAS,
            coeff: if N == 1 {
                word(self.coeff as u64)
            } else {
                unpair(self.coeff)
            },
        };
        pack::<T, N>(x, self.kind, dpd)
    }
}

// The declets of a 256-bit word take long enough for one shared copy.
impl Fields {
    /// Decode every bit pattern of 256 bits.
    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) const fn unpack((bits, dpd): Tagged<4>) -> Self {
        if dpd {
            return Self::unpack_dpd(bits);
        }
        unpack!(K256, 4, (bits, false), |m| Bits256::from_limbs(m))
    }

    /// Decode every DPD word.
    const fn unpack_dpd(bits: [u64; 4]) -> Self {
        unpack!(K256, 4, (bits, true), |m| Bits256::from_limbs(m))
    }

    /// Encode any value that already fits the format.
    #[cfg_attr(not(debug_assertions), inline(always))]
    pub(super) const fn pack(self, dpd: bool) -> [u64; 4] {
        if dpd {
            return self.pack_dpd();
        }
        pack::<K256, 4>(self.biased(), self.kind, false)
    }

    /// Encode any value in DPD.
    const fn pack_dpd(self) -> [u64; 4] {
        pack::<K256, 4>(self.biased(), self.kind, true)
    }

    /// Sign, biased exponent and coefficient or payload.
    #[cfg_attr(not(debug_assertions), inline(always))]
    const fn biased(self) -> Finite<4> {
        Finite {
            neg: self.neg,
            exp: self.exp + K256::BIAS,
            coeff: self.coeff.into_limbs(),
        }
    }
}

#[cfg(test)]
mod tests;
