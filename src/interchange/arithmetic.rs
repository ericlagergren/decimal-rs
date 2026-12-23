//! Arithmetic on unpacked interchange fields. All precision and exponent
//! limits come from the destination word, independent of the alloc feature.

use core::cmp::Ordering;

use super::encoding::{Decoded as Word, Format};
use crate::{
    Kind, Rounding, Status,
    bounded::{Value, Wide, ten},
};

/// A quiet invalid result, without an implementation-specific diagnostic.
const INVALID: (Word, Status) = (Word::special(false, Kind::Quiet), Status::INVALID_OPERATION);

/// Quiet the leftmost signaling diagnostic before considering quiet NaNs.
fn nan(args: &[Word]) -> Option<(Word, Status)> {
    let x = args
        .iter()
        .find(|x| x.kind == Kind::Signaling)
        .or_else(|| args.iter().find(|x| x.kind == Kind::Quiet))?;
    let flags = if x.kind == Kind::Signaling {
        Status::INVALID_OPERATION
    } else {
        Status::EMPTY
    };
    Some((
        Word {
            kind: Kind::Quiet,
            ..*x
        },
        flags,
    ))
}

impl Format {
    /// Directed overflow can return the largest finite value. Every
    /// overflow also signals rounded and inexact, even for an exact sum.
    fn overflow(self, neg: bool, r: Rounding) -> (Word, Status) {
        let z = if r.increment(neg, 9, Ordering::Greater) {
            Word::special(neg, Kind::Infinite)
        } else {
            Word::finite(neg, 10u128.pow(self.p as u32) - 1, self.etop())
        };
        (z, Status::OVERFLOW | Status::INEXACT | Status::ROUNDED)
    }

    /// Align coefficients in one word when the exponent gap permits it.
    #[inline]
    pub(super) fn add(self, a: Word, mut b: Word, sub: bool, r: Rounding) -> (Word, Status) {
        if a.kind != Kind::Finite || b.kind != Kind::Finite {
            if let Some(z) = nan(&[a, b]) {
                return z;
            }
            b.neg ^= sub;
            return if a.kind == b.kind && a.neg != b.neg {
                INVALID
            } else if a.kind == Kind::Infinite {
                (a, Status::EMPTY)
            } else {
                (b, Status::EMPTY)
            };
        }
        b.neg ^= sub;
        let floor = r == Rounding::Floor;
        let (x, y) = if a.exp >= b.exp { (a, b) } else { (b, a) };
        let gap = x.exp - y.exp;
        if gap <= 38
            && let Some(m) = x
                .coeff
                .checked_mul(super::coefficient::align_power(gap as usize))
        {
            let (neg, z) = if x.neg == y.neg {
                (x.neg, m.checked_add(y.coeff))
            } else if m == y.coeff {
                (floor, Some(0))
            } else if m > y.coeff {
                (x.neg, Some(m - y.coeff))
            } else {
                (y.neg, Some(y.coeff - m))
            };
            if let Some(m) = z {
                if m >= 10u128.pow(self.p as u32) {
                    // A carry at the largest quantum already exceeds
                    // the exponent range. No wide division is necessary.
                    if y.exp == self.etop() {
                        return self.overflow(neg, r);
                    }
                    if let Some(result) = self.reduce_sum(neg, m, y.exp, r) {
                        return result;
                    }
                    return self.round_exact(neg, m, y.exp, r);
                }
                let tiny = m != 0
                    && y.exp < 1 - self.emax
                    && y.exp + i64::from(m.ilog10()) < 1 - self.emax;
                return (
                    Word::finite(neg, m, y.exp),
                    if tiny {
                        Status::SUBNORMAL
                    } else {
                        Status::EMPTY
                    },
                );
            }
        }
        self.round_sum(a, b, floor, r)
    }

    /// Inline the exact product guard into each format so the precision,
    /// exponent bounds and presence of a fused addend are constants.
    #[inline(always)]
    pub(super) fn product(self, a: Word, b: Word, c: Option<Word>, r: Rounding) -> (Word, Status) {
        if a.kind == Kind::Finite && b.kind == Kind::Finite {
            // In decimal32 and decimal64 both coefficients fit in u64.
            // Conversely, two coefficients at least 2^64 always overflow
            // u128. Skip the checked multiply in both cases.
            let small = if self.p <= 16 {
                Some(a.coeff * b.coeff)
            } else if a.coeff > u128::from(u64::MAX) && b.coeff > u128::from(u64::MAX) {
                None
            } else {
                a.coeff.checked_mul(b.coeff)
            };
            let e = a.exp + b.exp;
            let neg = a.neg ^ b.neg;
            if let Some(addend) = c {
                // Addition accepts a full u128 coefficient. Keep all
                // product digits, even beyond p, until after cancellation.
                // Its direct result path requires in-range exponents.
                if let Some(m) = small
                    && e >= self.etiny()
                    && e <= self.etop()
                {
                    return self.add(Word::finite(neg, m, e), addend, false, r);
                }
                if addend.kind == Kind::Finite {
                    return self.round_product(a, b, c, r);
                }
                return self.special_or_fused(a, b, c, r);
            }
            if let Some(m) = small
                && e >= 1 - self.emax
                && e <= self.etop()
                && m < 10u128.pow(self.p as u32)
            {
                return (Word::finite(neg, m, e), Status::EMPTY);
            }
            return self.finish_product(a, b, small, r);
        }
        self.special_or_fused(a, b, c, r)
    }

    /// Round a finite, non-fused product that exceeded the fast path's
    /// coefficient or exponent bounds. Keep its wide temporaries out of
    /// the caller's stack frame.
    #[inline(never)]
    fn finish_product(self, a: Word, b: Word, small: Option<u128>, r: Rounding) -> (Word, Status) {
        if let Some(z) = self.reduce_product(a, b, small, r) {
            return z;
        }
        if let Some(m) = small {
            return self.round_exact(a.neg ^ b.neg, m, a.exp + b.exp, r);
        }
        self.round_product(a, b, None, r)
    }

    /// Preserve special-value handling and the single rounding of FMA.
    fn special_or_fused(self, a: Word, b: Word, c: Option<Word>, r: Rounding) -> (Word, Status) {
        let inf = a.kind == Kind::Infinite || b.kind == Kind::Infinite;
        if inf
            && ((a.kind == Kind::Finite && a.coeff == 0)
                || (b.kind == Kind::Finite && b.coeff == 0))
        {
            return INVALID;
        }
        if let Some(z) = nan(&[a, b, c.unwrap_or(a)]) {
            return z;
        }
        if inf {
            let neg = a.neg ^ b.neg;
            if c.is_some_and(|c| c.kind == Kind::Infinite && c.neg != neg) {
                return INVALID;
            }
            return (Word::special(neg, Kind::Infinite), Status::EMPTY);
        }
        if let Some(c) = c
            && c.kind == Kind::Infinite
        {
            return (c, Status::EMPTY);
        }
        self.round_product(a, b, c, r)
    }

    /// Divide with the preferred exponent of an exact quotient.
    #[inline]
    pub(super) fn divide(self, a: Word, b: Word, r: Rounding) -> (Word, Status) {
        if (a.kind != Kind::Finite || b.kind != Kind::Finite)
            && let Some(z) = nan(&[a, b])
        {
            return z;
        }
        let neg = a.neg ^ b.neg;
        if a.kind == Kind::Infinite {
            if b.kind == Kind::Infinite {
                return INVALID;
            }
            return (Word::special(neg, Kind::Infinite), Status::EMPTY);
        }
        if b.kind == Kind::Infinite {
            return (Word::finite(neg, 0, self.etiny()), Status::CLAMPED);
        }
        if b.coeff == 0 {
            if a.coeff == 0 {
                return (INVALID.0, INVALID.1 | Status::DIVISION_UNDEFINED);
            }
            return (Word::special(neg, Kind::Infinite), Status::DIVISION_BY_ZERO);
        }
        if a.coeff == 0 {
            return self.round_exact(neg, 0, a.exp - b.exp, r);
        }
        // In the two smaller formats the dividend needs at most
        // 32 digits. Produce exactly p digits and round straight from
        // the remainder whenever the exponent is in the normal range.
        if self.p <= 16 {
            let p = self.p as u32;
            let limit = 10u128.pow(p);
            let mut k = p - 1 + b.coeff.ilog10() - a.coeff.ilog10();
            let mut m = a.coeff * 10u128.pow(k);
            if m < b.coeff * (limit / 10) {
                m *= 10;
                k += 1;
            }
            let mut e = a.exp - b.exp - i64::from(k);
            let mut q = (m / b.coeff) as u64;
            let rem = m % b.coeff;
            if rem == 0 {
                while k != 0 && q.is_multiple_of(10) {
                    q /= 10;
                    k -= 1;
                    e += 1;
                }
                if e >= 1 - self.emax && e <= self.etop() {
                    return (Word::finite(neg, u128::from(q), e), Status::EMPTY);
                }
                return self.round_exact(neg, u128::from(q), e, r);
            }
            if e >= self.etiny() && e < self.etop() {
                let half = crate::midpoint::compare_half(rem, b.coeff);
                if r.increment(neg, (q % 10) as u8, half) {
                    q += 1;
                    if u128::from(q) == limit {
                        q /= 10;
                        e += 1;
                    }
                }
                return (
                    Word::finite(neg, u128::from(q), e),
                    Status::ROUNDED | Status::INEXACT,
                );
            }
            // Underflow may require dropping more places. Defer the
            // only rounding until the final quantum has been chosen.
        } else if let Some(z) = self.divide128(a, b, r) {
            return z;
        }
        self.round_quotient(a, b, r)
    }

    /// A truncating quotient must fit in p digits. Checking its order
    /// first bounds both alignment shifts even at opposite exponent limits.
    pub(super) fn remainder(self, a: Word, b: Word, r: Rounding) -> (Word, Status) {
        if let Some(z) = nan(&[a, b]) {
            return z;
        }
        if a.kind == Kind::Infinite {
            return INVALID;
        }
        if b.kind == Kind::Infinite {
            return self.round(a.wide(), r);
        }
        if b.coeff == 0 {
            return if a.coeff == 0 {
                (INVALID.0, INVALID.1 | Status::DIVISION_UNDEFINED)
            } else {
                INVALID
            };
        }
        let e = a.exp.min(b.exp);
        if a.coeff == 0 {
            return (Word::finite(a.neg, 0, e), Status::EMPTY);
        }
        // If both aligned coefficients fit in u128, a single native
        // division gives both the quotient bound and the remainder.
        let align = |v: Word| {
            let n = (v.exp - e) as u32;
            if n == 0 {
                Some(v.coeff)
            } else {
                v.coeff.checked_mul(10u128.checked_pow(n)?)
            }
        };
        if let (Some(u), Some(v)) = (align(a), align(b)) {
            let limit = 10u128.pow(self.p as u32);
            if u / v >= limit {
                return (INVALID.0, INVALID.1 | Status::DIVISION_IMPOSSIBLE);
            }
            let m = u % v;
            if m < limit {
                return self.exact_remainder(a.neg, m, e);
            }
            // If |a| < |b|, the preferred exponent can require
            // dropping trailing zeros even though the value is exact.
            return self.round(Value::new(a.neg, Wide::from(m), e), r);
        }
        let delta = a.wide().adjusted() - b.wide().adjusted();
        if delta > self.p as i64 {
            return (INVALID.0, INVALID.1 | Status::DIVISION_IMPOSSIBLE);
        }
        if delta < 0 {
            return self.round(a.wide().sum(Word::finite(a.neg, 0, e).wide(), false), r);
        }
        let (q, m) = (Wide::from(a.coeff) * ten((a.exp - e) as usize))
            .div_rem(Wide::from(b.coeff) * ten((b.exp - e) as usize));
        if q >= ten(self.p) {
            return (INVALID.0, INVALID.1 | Status::DIVISION_IMPOSSIBLE);
        }
        // With a nonzero quotient, the remainder is smaller than
        // whichever coefficient did not require an alignment shift.
        self.exact_remainder(a.neg, m.wrapping_to(), e)
    }

    /// An exact subnormal raises Subnormal alone.
    #[inline]
    fn exact_remainder(self, negative: bool, m: u128, e: i64) -> (Word, Status) {
        let tiny = m != 0 && e < 1 - self.emax && e + i64::from(m.ilog10()) < 1 - self.emax;
        (
            Word::finite(negative, m, e),
            if tiny {
                Status::SUBNORMAL
            } else {
                Status::EMPTY
            },
        )
    }

    /// A nonzero interchange square root is always normal. For the
    /// smaller formats the scaled radicand fits in 128 bits. For an
    /// integer root q, the midpoint is q² + q + 1/4, so no tie occurs.
    #[inline(always)]
    pub(super) fn sqrt(self, x: Word, r: Rounding) -> (Word, Status) {
        if x.kind >= Kind::Quiet {
            return (
                Word {
                    kind: Kind::Quiet,
                    ..x
                },
                if x.kind == Kind::Signaling {
                    Status::INVALID_OPERATION
                } else {
                    Status::EMPTY
                },
            );
        }
        let e = x.exp.div_euclid(2);
        if x.kind == Kind::Finite && x.coeff == 0 {
            return (Word::finite(x.neg, 0, e), Status::EMPTY);
        }
        if x.neg {
            return INVALID;
        }
        if x.kind == Kind::Infinite {
            return (x, Status::EMPTY);
        }
        let m = x.coeff * if x.exp % 2 != 0 { 10 } else { 1 };
        let root = m.isqrt();
        if root * root == m {
            return (Word::finite(false, root, e), Status::EMPTY);
        }
        if self.p <= 16 {
            let shift = self.p as u32 - 1 - root.ilog10();
            let scaled = m * 10u128.pow(shift * 2);
            let q = scaled.isqrt();
            // At the top of the decade the radicand is at most
            // 10^(2p) - 10^p, just below the final midpoint squared.
            // Only directed rounding can carry into the next decade.
            if r == Rounding::HalfEven {
                let z = q + u128::from(scaled - q * q > q);
                return (
                    Word::finite(false, z, e - i64::from(shift)),
                    Status::ROUNDED | Status::INEXACT,
                );
            }
            let half = if scaled - q * q > q {
                Ordering::Greater
            } else {
                Ordering::Less
            };
            let mut z = q + u128::from(r.increment(false, (q % 10) as u8, half));
            let mut exp = e - i64::from(shift);
            if z == 10u128.pow(self.p as u32) {
                z /= 10;
                exp += 1;
            }
            return (
                Word::finite(false, z, exp),
                Status::ROUNDED | Status::INEXACT,
            );
        }
        self.round(x.wide().sqrt(self.p as i64), r)
    }

    /// Set a quantum without double rounding. Quantize can signal
    /// Subnormal but never Underflow.
    pub(super) fn quantize(self, x: Word, scale: i64, r: Rounding) -> (Word, Status) {
        if let Some(z) = nan(&[x]) {
            return z;
        }
        let e = scale.saturating_neg();
        if x.kind == Kind::Infinite || e < self.etiny() || e > self.emax {
            return INVALID;
        }
        if x.coeff == 0 {
            return self.round(Value::new(x.neg, Wide::ZERO, e), r);
        }
        if x.exp + i64::from(x.coeff.ilog10()) - e >= self.p as i64 {
            return INVALID;
        }
        let (v, lost) = if e <= x.exp {
            (
                Value::new(
                    x.neg,
                    Wide::from(x.coeff * 10u128.pow((x.exp - e) as u32)),
                    e,
                ),
                false,
            )
        } else {
            x.round_to(e, r)
        };
        if v.m >= ten(self.p) || (!v.m.is_zero() && v.adjusted() > self.emax) {
            return INVALID;
        }
        let (z, mut flags) = self.round(v, r);
        if e > x.exp {
            flags |= Status::ROUNDED;
        }
        if lost {
            flags |= Status::INEXACT;
        }
        (z, flags)
    }

    /// At a power of ten the predecessor can have an extra fractional place.
    pub(super) fn next(self, x: Word, down: bool) -> Word {
        if x.kind >= Kind::Quiet {
            return Word {
                kind: Kind::Quiet,
                ..x
            };
        }
        let limit = 10u128.pow(self.p as u32);
        if x.kind == Kind::Infinite {
            return if x.neg == down {
                x
            } else {
                Word::finite(x.neg, limit - 1, self.etop())
            };
        }
        if x.coeff == 0 {
            return Word::finite(down, 1, self.etiny());
        }
        let shift = (self.p as i64 - 1 - i64::from(x.coeff.ilog10())).min(x.exp - self.etiny());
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
    pub(super) fn toward(self, x: Word, y: Word) -> Word {
        if let Some((z, _)) = nan(&[x, y]) {
            return z;
        }
        match x.compare(y) {
            Some(Ordering::Equal) => Word { neg: y.neg, ..x },
            order => self.next(x, order == Some(Ordering::Greater)),
        }
    }
}
