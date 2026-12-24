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
    integer::extend,
    midpoint::compare_half,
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
}

#[cfg(test)]
mod tests {
    use super::{Format, Rounding, Status, Value, Word, extend};
    use crate::bounded::Wide;

    const MODES: [Rounding; 8] = [
        Rounding::HalfEven,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::Down,
        Rounding::Up,
        Rounding::Floor,
        Rounding::Ceiling,
        Rounding::ZeroFiveUp,
    ];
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

    #[test]
    fn scanned_input_matches_general_rounding() {
        for (bits, exponent_bits, p, emax) in FORMATS {
            let f = Format {
                bits,
                exponent_bits,
                p,
                emax,
            };
            let ends = [0, f.etiny(), 1 - emax, f.etop(), emax];
            for m in core::iter::once(0).chain(coefficients(37)) {
                for e in ends.into_iter().flat_map(|x| x - 40..=x + 3) {
                    for r in MODES {
                        for neg in [false, true] {
                            let (x, a) = f.scanned(neg, m, e, r);
                            let (y, b) = f.round(Value::new(neg, extend(m), e), r);
                            assert_eq!(
                                (x.neg, x.kind, x.coeff, x.exp, a),
                                (y.neg, y.kind, y.coeff, y.exp, b),
                                "{p} {m}e{e} {r:?}"
                            );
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
            crate::round::rounded_cut(Value::new(true, extend(m), exp), e - exp, r)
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
