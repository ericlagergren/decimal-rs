//! The BID and DPD encodings share the sign and special-value
//! fields. Finite numbers differ in how the exponent and the
//! leading bits of the coefficient share the combination field.

#[cfg(feature = "alloc")]
use crate::{Decimal, Small};
use crate::{
    Kind,
    dpd::{DECODE, ENCODE},
};

/// Field widths and arithmetic limits of one interchange format.
#[derive(Copy, Clone, Debug)]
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

impl Format {
    /// Minimum quantum exponent of the format.
    pub(super) const fn etiny(self) -> i64 {
        2 - self.emax - self.p as i64
    }

    /// Maximum quantum exponent of the format.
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
        let mut tail = 0;
        // After the sign and five combination bits come
        // exponent_bits - 2 continuation bits. The remaining
        // k bits hold whole declets in DPD, or the diagnostic
        // payload for a BID NaN.
        let k = s - 5 - (self.exponent_bits - 2);
        if dpd {
            let mut shift = 0;
            while shift < k {
                tail |= (ENCODE[(m % 1000) as usize] as u128) << shift;
                m /= 1000;
                shift += 10;
            }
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
            let mut i = k / 10;
            while i != 0 {
                i -= 1;
                m = m * 1000 + DECODE[((bits >> (i * 10)) & 1023) as usize] as u128;
            }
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

            // An out-of-range coefficient denotes zero. Keep
            // the sign and quantum of a finite input.
            if m >= 10u128.pow(self.p as u32 - nan as u32) {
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
