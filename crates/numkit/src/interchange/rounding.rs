//! Conditions of the final rounding, shared by BID and DPD.

use crate::Status;
#[cfg(verus_keep_ghost)]
use crate::contract;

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
