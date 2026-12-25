//! Decimal128 division and adjacent numbers on unpacked interchange fields.

use core::cmp::Ordering;

use super::encoding::{Decoded as Word, Format};
use crate::{Kind, Rounding, Status};

/// Share the precedence of NaNs between coefficient widths.
macro_rules! diagnostics {
    ($word:ident) => {
        /// Quiet the leftmost signaling diagnostic before considering quiet NaNs.
        const fn nan(mut args: &[$word]) -> Option<($word, Status)> {
            let mut quiet = None;
            while let [x, rest @ ..] = args {
                match x.kind {
                    Kind::Signaling => {
                        return Some((
                            $word {
                                kind: Kind::Quiet,
                                ..*x
                            },
                            Status::INVALID_OPERATION,
                        ));
                    }
                    Kind::Quiet if quiet.is_none() => quiet = Some((*x, Status::EMPTY)),
                    _ => {}
                }
                args = rest;
            }
            quiet
        }
    };
}
pub(super) use diagnostics;
diagnostics!(Word);

impl Format {
    /// Divide decimal128 numbers with the preferred exponent of an exact
    /// quotient. The other widths use the limb kernel.
    #[inline(always)]
    pub(super) const fn divide(self, a: Word, b: Word, r: Rounding) -> (Word, Status) {
        self.division_dispatch(
            a,
            b,
            r,
            cfg!(target_arch = "aarch64"),
            &crate::bounded::compact::POW10,
        )
    }

    /// At a power of ten the predecessor can have an extra fractional place.
    pub(super) const fn next(self, x: Word, down: bool) -> Word {
        if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
            return Word {
                kind: Kind::Quiet,
                ..x
            };
        }
        let limit = 10u128.pow(self.p as u32);
        if matches!(x.kind, Kind::Infinite) {
            return if x.neg == down {
                x
            } else {
                Word::finite(x.neg, limit - 1, self.etop())
            };
        }
        if x.coeff == 0 {
            return Word::finite(down, 1, self.etiny());
        }
        let room = self.p as i64 - 1 - x.coeff.ilog10() as i64;
        let available = x.exp - self.etiny();
        let shift = if room < available { room } else { available };
        let mut e = x.exp - shift;
        let mut m = x.coeff * 10u128.pow(shift as u32);
        if x.neg == down {
            m += 1;
            if m == limit {
                if e == self.etop() {
                    return Word::special(x.neg, Kind::Infinite);
                }
                m /= 10;
                e += 1;
            }
        } else if m == limit / 10 && e > self.etiny() {
            m = limit - 1;
            e -= 1;
        } else {
            m -= 1;
        }
        Word::finite(x.neg, m, e)
    }

    /// Equal numbers retain the source quantum and take the target sign.
    pub(super) const fn toward(self, x: Word, y: Word) -> Word {
        if let Some((z, _)) = nan(&[x, y]) {
            return z;
        }
        match crate::traits::order::compare(x.wide(), x.kind, y.wide(), y.kind, false) {
            Ordering::Equal => Word { neg: y.neg, ..x },
            order => self.next(x, matches!(order, Ordering::Greater)),
        }
    }
}
