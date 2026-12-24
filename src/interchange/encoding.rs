//! The BID and DPD encodings share the sign and special-value
//! fields. Finite numbers differ in how the exponent and the
//! leading bits of the coefficient share the combination field.

#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecAdd, SpecSub, int};

#[cfg(feature = "alloc")]
use crate::{Decimal, Small};
use crate::{
    Kind,
    dpd::{DECODE, ENCODE},
};

/// Field widths and arithmetic limits of one interchange format.
#[derive(Copy, Clone, Debug)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct Format {
    /// Total interchange width, including the sign bit.
    pub(super) bits: u32,
    /// Includes the two bits carried by the combination field.
    pub(super) exponent_bits: u32,
    /// Coefficient digits.
    pub(super) p: usize,
    /// Largest adjusted exponent.
    pub(super) emax: i64,
}

/// Decoded interchange fields shared by BID and DPD.
/// Even the largest decimal128 coefficient fits in a single word.
#[derive(Copy, Clone, Debug)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub struct Decoded {
    /// Raw sign, including on zeros and NaNs.
    pub(crate) neg: bool,
    /// Finite, infinity, quiet NaN or signaling NaN.
    pub(crate) kind: Kind,
    /// Unbiased exponent, zero for nonfinite values.
    pub(crate) exp: i64,
    /// Coefficient or diagnostic digits, with redundant encodings removed.
    pub(crate) coeff: u128,
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
impl Decoded {
    /// Constructs a finite word before encoding.
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(z =>
        ensures z.neg == neg, z.kind == Kind::Finite, z.coeff == coeff, z.exp == exp,
    ))]
    pub(crate) const fn finite(neg: bool, coeff: u128, exp: i64) -> Self {
        Self {
            neg,
            kind: Kind::Finite,
            coeff,
            exp,
        }
    }

    /// Constructs a special value with zero payload.
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(z =>
        ensures z.neg == neg, z.kind == kind, z.coeff == 0, z.exp == 0,
    ))]
    pub(crate) const fn special(neg: bool, kind: Kind) -> Self {
        Self {
            neg,
            kind,
            coeff: 0,
            exp: 0,
        }
    }
}

#[cfg(feature = "alloc")]
impl Decoded {
    /// Extracts fields after rounding to an interchange context.
    pub(crate) const fn from_rounded(x: &Decimal) -> Option<Self> {
        let Small(coeff) = x.coeff else { return None };
        Some(Self {
            neg: x.neg,
            kind: x.kind,
            exp: x.exp,
            coeff,
        })
    }

    /// Expands the fields without any additional rounding.
    pub(super) const fn decimal(self) -> Decimal {
        Decimal {
            neg: self.neg,
            kind: self.kind,
            exp: self.exp,
            coeff: Small(self.coeff),
        }
    }
}

/// Select the low n bits, where n is strictly smaller than 128.
const fn mask(n: u32) -> u128 {
    (1u128 << n) - 1
}

/// Six declets occupy 60 bits and encode 18 decimal digits.
const GROUP: u128 = 1_000_000_000_000_000_000;

/// Return the leading digit and a group of at most six declets.
#[inline(always)]
pub(super) const fn pack(mut m: u64, bits: u32) -> (u64, u64) {
    let mut shift = 0;
    let mut word = 0;
    while shift < bits {
        #[expect(
            clippy::indexing_slicing,
            reason = "the remainder modulo 1000 indexes 1000 entries"
        )]
        let declet = ENCODE[(m % 1000) as usize];
        word |= (declet as u64) << shift;
        m /= 1000;
        shift += 10;
    }
    (m, word)
}

/// Preserve all 24 redundant declets by deriving both tables from DECODE.
#[cfg(feature = "large-dpd-tables")]
#[expect(
    clippy::indexing_slicing,
    reason = "all indices are checked at compile time"
)]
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
#[expect(
    clippy::indexing_slicing,
    reason = "masked ten-bit indices into 1024-entry tables"
)]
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

/// Accumulate at most six declets. Masking ignores adjacent fields and
/// the table accepts all 24 redundant declet patterns.
#[inline(always)]
const fn unpack(mut m: u64, word: u64, mut bits: u32) -> u64 {
    #[cfg(feature = "large-dpd-tables")]
    if bits > 20 {
        // Five declets follow a leading digit. For the six-declet low
        // group of decimal128 the initial value m is always zero.
        let hi = group(word >> 30, bits == 60);
        return m * 1_000_000_000_000_000 + hi * 1_000_000_000 + group(word, true);
    }
    while bits != 0 {
        bits -= 10;
        #[expect(
            clippy::indexing_slicing,
            reason = "a ten-bit declet indexes 1024 entries"
        )]
        let digits = DECODE[((word >> bits) & 1023) as usize];
        m = m * 1000 + digits as u64;
    }
    m
}

/// Append at most six declets to leading digits, ignoring higher bits.
#[inline(always)]
pub(super) const fn declets(lead: u64, word: u64, bits: u32) -> u64 {
    unpack(lead, word, bits)
}

impl Format {
    /// Minimum quantum exponent of the format.
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(e =>
        requires crate::contract::format(self),
        ensures e == 2 - self.emax as int - self.p as int,
    ))]
    pub(super) const fn etiny(self) -> i64 {
        2 - self.emax - self.p as i64
    }

    /// Maximum quantum exponent of the format.
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(e =>
        requires crate::contract::format(self),
        ensures e == self.emax as int + 1 - self.p as int,
    ))]
    pub(super) const fn etop(self) -> i64 {
        self.emax + 1 - self.p as i64
    }

    /// The caller has already rounded the coefficient and
    /// checked the exponent against the destination format.
    #[inline(always)]
    pub(super) const fn encode(self, x: Decoded, dpd: bool) -> u128 {
        let s = self.bits - 1;
        let sign = (x.neg as u128) << s;
        if matches!(x.kind, Kind::Infinite) {
            return sign | 30 << (s - 5);
        }
        let mut m = x.coeff;
        let nan = matches!(x.kind, Kind::Quiet | Kind::Signaling);
        // The trailing coefficient holds 2, 5, 8 or 11 declets. Split
        // decimal96 and decimal128 once at 10^18 so both groups fit in u64. The
        // remaining digit is carried in the combination field.
        let k = s - 5 - (self.exponent_bits - 2);
        let mut tail = 0;
        if dpd {
            let (head, low) = if k > 60 {
                // m < 10^34, so this cut leaves at most 16 digits above it.
                let (high, low) = super::reciprocal::split(m, 18);
                let (lead, top) = pack(high, k - 60);
                (lead, (top as u128) << 60 | pack(low, 60).1 as u128)
            } else {
                let (lead, low) = pack(m as u64, k);
                (lead, low as u128)
            };
            m = head as u128;
            tail = low;
        }
        if nan {
            return sign
                | 31 << (s - 5)
                | (matches!(x.kind, Kind::Signaling) as u128) << (s - 6)
                | tail
                | m;
        }
        let e = (x.exp - self.etiny()) as u128;
        if dpd {
            let high = e >> (self.exponent_bits - 2);
            // Small leading digits use three bits. For 8 or
            // 9, the prefix 11 frees two positions for the
            // exponent and leaves one bit for the digit.
            let comb = if m >= 8 {
                24 | (high << 1) | (m & 1)
            } else {
                high << 3 | m
            };
            return sign | comb << (s - 5) | (e & mask(self.exponent_bits - 2)) << k | tail;
        }

        // BID steering bits 11 move the exponent down by two
        // bits. The coefficient then has an implicit 100 prefix.
        let w = s - self.exponent_bits;
        if m <= mask(w) {
            sign | e << w | m
        } else {
            sign | 3 << (s - 2) | e << (w - 2) | (m & mask(w - 2))
        }
    }

    /// Decode every bit pattern, including noncanonical coefficients and
    /// special values.
    #[inline(always)]
    pub(super) const fn decode(self, bits: u128, dpd: bool) -> Decoded {
        let s = self.bits - 1;
        let neg = bits >> s != 0;
        let comb = (bits >> (s - 5)) & 31;
        if comb == 30 {
            return Decoded {
                neg,
                kind: Kind::Infinite,
                exp: 0,
                coeff: 0,
            };
        }
        let nan = comb == 31;
        let k = s - 5 - (self.exponent_bits - 2);
        let mut m;
        let e;
        if dpd {
            let high = if comb >= 24 {
                (comb >> 1) & 3
            } else {
                comb >> 3
            };
            e = high << (self.exponent_bits - 2) | (bits >> k) & mask(self.exponent_bits - 2);
            m = if nan {
                0
            } else if comb >= 24 {
                8 | (comb & 1)
            } else {
                comb & 7
            };
            m = if k > 60 {
                let top = unpack(m as u64, (bits >> 60) as u64, k - 60);
                top as u128 * GROUP + unpack(0, bits as u64, 60) as u128
            } else {
                unpack(m as u64, bits as u64, k) as u128
            };
        } else {
            let w = s - self.exponent_bits;
            if nan {
                e = 0;
                m = bits & mask(k);
            } else if comb >= 24 {
                e = bits >> (w - 2) & mask(self.exponent_bits);
                m = 1 << w | (bits & mask(w - 2));
            } else {
                e = bits >> w & mask(self.exponent_bits);
                m = bits & mask(w);
            }

            // Keep the power constant per format. A NaN has one fewer
            // digit of payload. Out-of-range coefficients become zero
            // without changing the sign or the finite quantum.
            let limit = 10u128.pow(self.p as u32);
            let bound = if nan { limit / 10 } else { limit };
            if m >= bound {
                m = 0;
            }
        }
        if nan {
            return Decoded {
                neg,
                kind: if bits & (1 << (s - 6)) != 0 {
                    Kind::Signaling
                } else {
                    Kind::Quiet
                },
                exp: 0,
                coeff: m,
            };
        }
        Decoded {
            neg,
            kind: Kind::Finite,
            coeff: m,
            exp: e as i64 + self.etiny(),
        }
    }
}
