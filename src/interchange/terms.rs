//! Finite paths that retain a full coefficient until the final rounding.
#[cfg(verus_keep_ghost)]
use vstd::prelude::{SpecNeg, SpecOrd, proof, verus_spec};

use super::encoding::{Decoded as Word, Format};
use crate::{Rounding, Status, bounded::Value};
#[cfg(verus_keep_ghost)]
use crate::{contract, term_math as math};

impl Format {
    /// A compact intermediate has no implicit tail.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(out =>
        requires contract::format(self), -2500000000 <= e <= 2500000000,
        ensures m == 0 ==> crate::dispatch::zero(self,neg,e as vstd::prelude::int,out),
    ))]
    pub(super) const fn round_exact(
        self,
        neg: bool,
        m: u128,
        e: i64,
        r: Rounding,
    ) -> (Word, Status) {
        let z = Word::finite(neg, m, e).wide();
        #[cfg(verus_keep_ghost)]
        proof! { math::ready(self,z,79); }
        self.round(z, r)
    }
}

impl Format {
    /// Produce an explicit guard before the precision and range checks.
    #[cfg_attr(verus_keep_ghost, verus_spec(out =>
        requires contract::format(self), math::operand(a), math::operand(b),
            a.coeff > 0, b.coeff > 0,
        ensures crate::dispatch::rounded(self,a,b,r,out),
    ))]
    pub(super) const fn round_quotient(self, a: Word, b: Word, r: Rounding) -> (Word, Status) {
        let z = Value::quotient(a, b, self.p as i64);
        #[cfg(verus_keep_ghost)]
        proof! { math::ready(self,z,self.p as vstd::prelude::nat); }
        let out = self.round(z, r);
        #[cfg(verus_keep_ghost)]
        proof! { assert(crate::dispatch::witness(self,a,b,r,out,z)); }
        out
    }
}
