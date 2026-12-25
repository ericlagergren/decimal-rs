//! Arithmetic limits and decoded fields of the formats of up to 128 bits.

#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecAdd, SpecSub, int};

use crate::Kind;
#[cfg(feature = "alloc")]
use crate::{Decimal, Small};

/// Arithmetic limits of one interchange format.
#[derive(Copy, Clone, Debug)]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
pub(super) struct Format {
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
}
