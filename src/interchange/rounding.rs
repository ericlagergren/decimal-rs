//! Final rounding shared by BID and DPD.

#[cfg(any(test, verus_keep_ghost))]
use core::cmp::Ordering;

#[cfg(any(test, verus_keep_ghost))]
use super::encoding::{Decoded as Word, Format};
use crate::Status;
#[cfg(verus_keep_ghost)]
use crate::contract;
#[cfg(any(test, verus_keep_ghost))]
use crate::{Kind, Rounding, bounded::Value};

/// All conditions raised by one rounding. Tininess is measured before
/// rounding, including when a carry produces a normal number.
#[inline]
#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(z =>
    ensures z.0 == contract::flags(clamped, discarded, lost, tiny, overflow),
))]
pub(super) const fn conditions(
    clamped: bool,
    discarded: bool,
    lost: bool,
    tiny: bool,
    overflow: bool,
) -> Status {
    let rounded = discarded || lost || overflow;
    let inexact = lost || overflow;
    let f = Status(
        (if clamped { Status::CLAMPED.0 } else { 0 })
            | (if rounded { Status::ROUNDED.0 } else { 0 })
            | (if inexact { Status::INEXACT.0 } else { 0 })
            | (if tiny { Status::SUBNORMAL.0 } else { 0 })
            | (if tiny && lost { Status::UNDERFLOW.0 } else { 0 })
            | (if overflow { Status::OVERFLOW.0 } else { 0 }),
    );
    #[cfg(verus_keep_ghost)]
    vstd::prelude::proof! {
        contract::masks(clamped, discarded, lost, tiny, overflow);
    }
    f
}

// Only tests round through this path. Production code uses the limb rounding.
#[cfg(any(test, verus_keep_ghost))]
impl Format {
    /// Round once to both the precision and exponent range. A sticky
    /// tail is always preceded by explicit guard digits.
    #[cfg_attr(verus_keep_ghost, vstd::prelude::verus_spec(z =>
        requires contract::round_input(self, v),
        ensures contract::round_result(self, v, r, z),
    ))]
    // The proof sits just above the default budget of ten. A solver of its own
    // keeps the cost independent of the other proofs.
    #[cfg_attr(verus_keep_ghost, verifier::rlimit(20))]
    #[cfg_attr(verus_keep_ghost, verifier::spinoff_prover)]
    pub(super) const fn round(self, v: Value, r: Rounding) -> (Word, Status) {
        let neg = v.neg;
        let low = self.etiny();
        let top = self.etop();
        if v.exact_zero() {
            let e = if v.e < low {
                low
            } else if v.e > top {
                top
            } else {
                v.e
            };
            let f = conditions(e != v.e, false, false, false, false);
            return (Word::finite(neg, 0, e), f);
        }
        #[cfg(verus_keep_ghost)]
        vstd::prelude::proof! { contract::round_cut(self, v); }
        let adj = v.adjusted();
        let tiny = adj < 1 - self.emax;
        let target = adj - self.p as i64 + 1;
        let lower = if low > v.e { low } else { v.e };
        let mut e = if target > lower { target } else { lower };
        let cut = e - v.e;
        let limit = crate::midpoint::power_of_ten(self.p as u32);
        let (mut m, lost, half) = v.cut_significand(cut);
        if lost && r.increment(neg, (m % 10) as u8, half) {
            m += 1;
        }
        if m == limit {
            m /= 10;
            e += 1;
        }
        let clamped = m == 0 || e > top;
        if e > top {
            let n = e - top;
            let shifted = if n >= self.p as i64 {
                None
            } else {
                m.checked_mul(crate::midpoint::power_of_ten(n as u32))
            };
            match shifted {
                Some(c) if c < limit => {
                    m = c;
                    e = top;
                }
                _ => {
                    let f = conditions(false, cut > 0, lost, tiny, true);
                    let z = if r.increment(neg, 9, Ordering::Greater) {
                        Word::special(neg, Kind::Infinite)
                    } else {
                        Word::finite(neg, limit - 1, top)
                    };
                    return (z, f);
                }
            }
        }
        let f = conditions(clamped, cut > 0, lost, tiny, false);
        (Word::finite(neg, m, e), f)
    }
}
