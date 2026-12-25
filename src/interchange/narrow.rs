//! Quantization and text input for coefficients of at most 38 digits.
//! The coefficient stays in one u128. Results that touch the exponent
//! limits use the general rounding, except when quantize sets the exponent.

use super::{
    encoding::{Decoded as Word, Format},
    reciprocal::{power, split, split_words},
};
use crate::{
    Rounding, Status,
    bounded::{Value, compact::compact_digits},
    limbs::{self, Limbs, Tables},
    midpoint::compare_half,
    traits::integer::extend,
};

/// Split off 18 digits.
#[inline]
pub(crate) const fn split_group(m: u128) -> (u128, u64) {
    let (q, r) = split_words([m as u64, (m >> 64) as u64, 0, 0], power(18));
    (q, r as u64)
}

/// Drop k places, 1 <= k <= 34, and round once. The quotient must be
/// below 10^34. Also report whether any nonzero digit was lost.
#[inline]
const fn rounded(neg: bool, m: u128, k: usize, r: Rounding) -> (u128, bool) {
    // The quotient of a short coefficient is always in range for split.
    if k <= 18 && m < power(16).divisor {
        let (q, rem) = split(m, k);
        if rem == 0 {
            return (q as u128, false);
        }
        let half = compare_half(rem as u128, power(k).divisor);
        return (
            (q + r.increment(neg, (q % 10) as u8, half) as u64) as u128,
            true,
        );
    }
    let (q, rem) = split_words([m as u64, (m >> 64) as u64, 0, 0], power(k));
    if rem == 0 {
        return (q, false);
    }
    let half = compare_half(rem, power(k).divisor);
    (q + r.increment(neg, (q % 10) as u8, half) as u128, true)
}

/// Conditions of a cut that removed at least one place.
const fn discarded(lost: bool) -> Status {
    if lost {
        Status(Status::ROUNDED.0 | Status::INEXACT.0)
    } else {
        Status::ROUNDED
    }
}

impl Format {
    /// Change the quantum to 10^e, for a finite coefficient and
    /// etiny <= e <= emax. Return None if the result needs more digits.
    #[inline(always)]
    pub(super) const fn rescale(self, x: Word, e: i64, r: Rounding) -> Option<(Word, Status)> {
        let (mut m, mut flags) = (x.coeff, Status::EMPTY);
        if m == 0 {
            // Only the quantum changes.
        } else if e <= x.exp {
            let k = x.exp - e;
            if k + compact_digits(m) as i64 > self.p as i64 {
                return None;
            }
            m *= power(k as usize).divisor;
        } else {
            let k = e - x.exp;
            let lost;
            // Beyond p places the value is below a tenth of a unit.
            (m, lost) = if k > self.p as i64 {
                let up = r.increment(x.neg, 0, core::cmp::Ordering::Less);
                (up as u128, true)
            } else {
                rounded(x.neg, m, k as usize, r)
            };
            flags = discarded(lost);
        }
        // The coefficient has at most p digits, so that only an
        // exponent beyond either end of the normal range needs care.
        let top = self.etop();
        if e > top {
            flags.0 |= Status::CLAMPED.0;
            if m != 0 {
                // Rounding up can carry past the largest exponent.
                if e + compact_digits(m) as i64 - 1 > self.emax {
                    return None;
                }
                m *= power((e - top) as usize).divisor;
            }
            return Some((Word::finite(x.neg, m, top), flags));
        }
        let low = 1 - self.emax;
        if e < low && m != 0 && e + (compact_digits(m) as i64) <= low {
            flags.0 |= Status::SUBNORMAL.0;
        }
        Some((Word::finite(x.neg, m, e), flags))
    }

    /// Round an exact input of at most 38 digits.
    #[inline]
    pub(super) const fn scanned(self, neg: bool, m: u128, e: i64, r: Rounding) -> (Word, Status) {
        let limit = power(self.p).divisor;
        if m < limit {
            if e >= 1 - self.emax && e <= self.etop() {
                return (Word::finite(neg, m, e), Status::EMPTY);
            }
        } else {
            let k = compact_digits(m) - self.p;
            let mut exp = e + k as i64;
            // A p-digit coefficient is normal even at Etiny. Leave room
            // for a carry at the top.
            if exp >= self.etiny() && exp < self.etop() {
                let (mut q, lost) = rounded(neg, m, k, r);
                if q == limit {
                    q = power(self.p - 1).divisor;
                    exp += 1;
                }
                return (Word::finite(neg, q, exp), discarded(lost));
            }
        }
        self.round(Value::new(neg, extend(m), e), r)
    }

    /// Round a number of any length.
    pub(super) const fn round_value(self, v: Value, r: Rounding) -> (Word, Status) {
        let (p, range) = (self.p as i64, (self.etiny(), self.etop()));
        match rounded_value(&v, p, range, r) {
            Some(([a, b, ..], e, flags)) => (Word::finite(v.neg, limbs::pair([a, b]), e), flags),
            None => self.round(v, r),
        }
    }
}

/// Drop the digits beyond p from a number of more than p digits, and round
/// once. Return the coefficient and exponent. None if the exponent
/// limits could matter, or the number is too long for the tables.
#[expect(
    clippy::indexing_slicing,
    reason = "every format has from 7 through 70 digits"
)]
pub(super) const fn rounded_value(
    v: &Value,
    p: i64,
    (least, top): (i64, i64),
    r: Rounding,
) -> Option<([u64; 4], i64, Status)> {
    let k = crate::bounded::digits(v.m) - p;
    // Leave room for a carry at the top.
    if k <= 0 || v.e + k < least || v.e + k >= top {
        return None;
    }
    let Some((q, lost)) = crate::fixed::narrowed_value(v, k, r) else {
        return None;
    };
    // A carry leaves one more digit, which is a zero.
    let limit = &<Limbs as Tables<4>>::TEN[p as usize].0;
    let (q, k) = if limbs::sub(q, *limit, false).1 {
        (q, k)
    } else {
        (<Limbs as Tables<4>>::TEN[p as usize - 1].0, k + 1)
    };
    Some((q, v.e + k, discarded(lost)))
}

#[cfg(test)]
mod tests {
    use ruint::Uint;

    use super::{Format, Rounding, Status, Value, Word, extend};
    use crate::{
        bounded::{Wide, ten},
        interchange::reference::{Answer, Exact, MODES, Model},
    };

    const FORMATS: [(u32, u32, usize, i64); 4] = [
        (32, 8, 7, 96),
        (64, 10, 16, 384),
        (96, 12, 25, 1536),
        (128, 14, 34, 6144),
    ];

    /// Powers of ten, their neighbors, midpoints and both word sizes.
    fn coefficients(p: u32) -> impl Iterator<Item = u128> {
        (0..p).flat_map(|k| {
            let ten = 10u128.pow(k);
            [
                ten,
                10 * ten - 1,
                5 * ten,
                5 * ten + 1,
                15 * ten,
                25 * ten,
                123 * (ten / 100) + 7,
            ]
        })
    }

    /// The fields in the form of the reference.
    fn answer((x, flags): (Word, Status)) -> Answer {
        (x.into(), flags)
    }

    #[test]
    fn scanned_input_matches_reference() {
        let mut i = 0u32;
        for (bits, exponent_bits, p, emax) in FORMATS {
            let f = Format {
                bits,
                exponent_bits,
                p,
                emax,
            };
            let model = Model::<1024, 16>::new(bits as usize);
            let ends = [0, f.etiny(), 1 - emax, f.etop(), emax];
            for m in core::iter::once(0).chain(coefficients(37)) {
                for e in ends.into_iter().flat_map(|x| x - 40..=x + 3) {
                    for r in MODES {
                        for neg in [false, true] {
                            // Without optimization, take a sample.
                            i += 1;
                            if cfg!(debug_assertions) && !i.is_multiple_of(7) {
                                continue;
                            }
                            let exact = Exact {
                                neg,
                                coeff: Uint::from(m),
                                exp: e,
                                tail: false,
                            };
                            let got = answer(f.scanned(neg, m, e, r));
                            assert_eq!(got, model.finish(exact, e, r), "{p} {m}e{e} {r:?}");
                        }
                    }
                }
            }
        }
    }

    /// The same for longer numbers, with and without a tail.
    #[test]
    fn long_input_matches_reference() {
        let mut values = std::vec![Wide::MAX >> 2, Wide::ONE << 128, Wide::ONE << 256];
        for k in 1..150 {
            let unit = ten(k);
            values.extend([
                unit,
                ten(k + 1) - Wide::ONE,
                unit + (unit >> 1),
                unit * Wide::from(25),
            ]);
            values.push(ten(k + 1) - (ten(k.saturating_sub(16)) >> 1));
        }
        for (bits, exponent_bits, p, emax) in FORMATS {
            let f = Format {
                bits,
                exponent_bits,
                p,
                emax,
            };
            let model = Model::<1024, 16>::new(bits as usize);
            for m in &values {
                let n = crate::bounded::digits(*m) - p as i64;
                for e in [
                    0,
                    f.etiny() - n - 1,
                    f.etiny() - n,
                    f.etop() - n - 1,
                    f.etop() - n,
                ] {
                    for (i, r) in MODES.into_iter().enumerate() {
                        for tail in [false, true] {
                            let mut v = Value::new(i % 2 == 0, *m, e);
                            v.tail = tail;
                            if tail && n < 1 {
                                // A tail needs a digit to discard before it.
                                continue;
                            }
                            let exact = Exact {
                                neg: v.neg,
                                coeff: Uint::from(*m),
                                exp: e,
                                tail,
                            };
                            let got = answer(f.round_value(v, r));
                            assert_eq!(got, model.finish(exact, e, r), "{p} {m}e{e} {tail} {r:?}");
                        }
                    }
                }
            }
        }
    }

    /// Cut with a wide division, then compare against the definition.
    #[test]
    fn rescaling_rounds_once() {
        for (bits, exponent_bits, p, emax) in FORMATS {
            let f = Format {
                bits,
                exponent_bits,
                p,
                emax,
            };
            let limit = 10u128.pow(p as u32);
            for m in core::iter::once(0)
                .chain(coefficients(p as u32))
                .filter(|m| *m < limit)
            {
                for exp in [f.etiny(), 1 - emax, -2, f.etop()] {
                    let near = exp - p as i64 - 1..=exp + p as i64 + 2;
                    for e in near.filter(|e| (f.etiny()..=emax).contains(e)) {
                        for r in MODES {
                            check(f, m, exp, e, r);
                        }
                    }
                }
            }
        }
    }

    fn check(f: Format, m: u128, exp: i64, e: i64, r: Rounding) {
        let label = std::format!("{} {m}e{exp} to {e} {r:?}", f.p);
        let (q, lost) = if e <= exp {
            (
                Wide::from(m) * Wide::from(10).pow(Wide::from(exp - e)),
                false,
            )
        } else {
            crate::traits::round::rounded_cut(Value::new(true, extend(m), exp), e - exp, r)
        };
        let digits = crate::bounded::digits(q);
        let fits =
            q < Wide::from(10).pow(Wide::from(f.p)) && (q.is_zero() || e + digits - 1 <= f.emax);
        let Some((z, flags)) = f.rescale(Word::finite(true, m, exp), e, r) else {
            assert!(!fits, "{label}");
            return;
        };
        assert!(fits, "{label}");
        let shift = (e - f.etop()).max(0);
        assert_eq!(z.exp, e - shift, "{label}");
        assert_eq!(
            Wide::from(z.coeff),
            q * Wide::from(10).pow(Wide::from(shift)),
            "{label}"
        );
        let tiny = !q.is_zero() && e + digits - 1 < 1 - f.emax;
        for (flag, want) in [
            (Status::INEXACT, lost),
            (Status::ROUNDED, e > exp && m != 0),
            (Status::CLAMPED, shift > 0),
            (Status::SUBNORMAL, tiny),
            (Status::UNDERFLOW, false),
        ] {
            assert_eq!(flags.contains(flag), want, "{label} {flags:?}");
        }
    }
}
