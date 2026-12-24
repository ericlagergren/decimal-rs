//! Decoded division shared by BID and DPD.
#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecOrd, int, proof, verus_spec};

use super::{
    encoding::{Decoded as Word, Format},
    reciprocal::{full_division, scaled_division},
};
use crate::{Kind, Rounding, Status, bounded::compact::compact_digits};
#[cfg(verus_keep_ghost)]
use crate::{contract, dispatch, short_division};

impl Format {
    /// Choose a coefficient path before testing the result exponent.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires contract::format(self), self.p == 34, dispatch::regular(a,b),
            dispatch::valid(a), dispatch::valid(b), short_division::table(powers),
        ensures dispatch::direct(self,a,b,mode,z),
    ))]
    pub(super) const fn divide128(
        self,
        a: Word,
        b: Word,
        mode: Rounding,
        narrow: bool,
        powers: &[u128; 39],
    ) -> Option<(Word, Status)> {
        let low = 1_000_000_000_000_000_000_000_000_000_000_000u128; // 10^33
        let parts = if a.coeff == b.coeff {
            #[cfg(verus_keep_ghost)]
            proof! { vstd::arithmetic::power::lemma_pow0(10); }
            (1, 0, 0)
        } else if a.coeff >= low && b.coeff >= low {
            full_division(a.coeff, b.coeff, narrow)
        } else {
            scaled_division(
                a.coeff,
                b.coeff,
                compact_digits(a.coeff),
                compact_digits(b.coeff),
                powers,
            )
        };
        let z = self.finish_division128(a, b, parts, mode);
        #[cfg(verus_keep_ghost)]
        proof! { assert(crate::newton::path(self,a,b,mode,z,parts)); }
        z
    }

    /// The remaining division paths require two nonzero finite operands.
    #[inline(always)]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires contract::format(self), dispatch::valid(a), dispatch::valid(b),
        ensures z.is_none() == dispatch::regular(a,b),
            z.is_some() ==> dispatch::special(self,a,b,z.unwrap()),
    ))]
    pub(super) const fn division_special(
        self,
        a: Word,
        b: Word,
        mode: Rounding,
    ) -> Option<(Word, Status)> {
        #[cfg(verus_keep_ghost)]
        proof! { dispatch::masks(); }
        let neg = a.neg != b.neg;
        let invalid = Word::special(false, Kind::Quiet);
        // A signaling diagnostic takes precedence, then the leftmost quiet one.
        match (a.kind, b.kind) {
            (Kind::Finite, Kind::Finite) => {}
            (Kind::Signaling, _) | (_, Kind::Signaling) => {
                let mut n = if matches!(a.kind, Kind::Signaling) {
                    a
                } else {
                    b
                };
                n.kind = Kind::Quiet;
                return Some((n, Status::INVALID_OPERATION));
            }
            (Kind::Quiet, _) => return Some((a, Status::EMPTY)),
            (_, Kind::Quiet) => return Some((b, Status::EMPTY)),
            (Kind::Infinite, Kind::Infinite) => return Some((invalid, Status::INVALID_OPERATION)),
            (Kind::Infinite, _) => {
                return Some((Word::special(neg, Kind::Infinite), Status::EMPTY));
            }
            (_, Kind::Infinite) => {
                return Some((Word::finite(neg, 0, self.etiny()), Status::CLAMPED));
            }
        }
        if b.coeff == 0 {
            if a.coeff == 0 {
                return Some((
                    invalid,
                    Status(Status::INVALID_OPERATION.0 | Status::DIVISION_UNDEFINED.0),
                ));
            }
            return Some((Word::special(neg, Kind::Infinite), Status::DIVISION_BY_ZERO));
        }
        if a.coeff == 0 {
            return Some(self.round_exact(neg, 0, a.exp - b.exp, mode));
        }
        None
    }

    /// Complete decimal128 division, deferring to the wide quotient only
    /// when the result exponent requires an additional range decision.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires contract::format(self), self.p == 34, dispatch::valid(a), dispatch::valid(b),
            short_division::table(powers),
        ensures dispatch::selected(self,a,b,mode,z),
    ))]
    pub(super) const fn division_dispatch(
        self,
        a: Word,
        b: Word,
        mode: Rounding,
        narrow: bool,
        powers: &[u128; 39],
    ) -> (Word, Status) {
        if let Some(z) = self.division_special(a, b, mode) {
            return z;
        }
        if let Some(z) = self.divide128(a, b, mode, narrow, powers) {
            return z;
        }
        self.round_quotient(a, b, mode)
    }
}
