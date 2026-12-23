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
    /// Round once to both the precision and exponent range. A sticky
    /// tail is always preceded by explicit guard digits.
    pub(super) fn round(self, v: Value, r: Rounding) -> (Word, Status) {
        let mut f = Status::EMPTY;
        let neg = v.neg;
        if v.m.is_zero() && !v.tail {
            let e = v.e.clamp(self.etiny(), self.etop());
            if e != v.e {
                f |= Status::CLAMPED;
            }
            return (Word::finite(neg, 0, e), f);
        }
        let adj = v.adjusted();
        let tiny = adj < 1 - self.emax;
        if tiny {
            f |= Status::SUBNORMAL;
        }
        let cut = (adj - self.p as i64 + 1).max(self.etiny()).max(v.e) - v.e;
        let (q, lost, half) = v.cut(cut);
        let mut m = q.wrapping_to::<u128>();
        let mut e = v.e + cut;
        if cut > 0 || lost {
            f |= Status::ROUNDED;
        }
        if lost {
            f |= Status::INEXACT;
            if tiny {
                f |= Status::UNDERFLOW;
            }
            if r.increment(neg, (m % 10) as u8, half) {
                m += 1;
            }
        }
        let limit = 10u128.pow(self.p as u32);
        if m == limit {
            m /= 10;
            e += 1;
        }
        if m == 0 {
            f |= Status::CLAMPED;
        }
        if e > self.etop() {
            let n = e - self.etop();
            if n >= self.p as i64 || m >= limit / 10u128.pow(n as u32) {
                f |= Status::OVERFLOW | Status::INEXACT | Status::ROUNDED;
                let z = if r.increment(neg, 9, Ordering::Greater) {
                    Word::special(neg, Kind::Infinite)
                } else {
                    Word::finite(neg, limit - 1, self.etop())
                };
                return (z, f);
            }
            m *= 10u128.pow(n as u32);
            e = self.etop();
            f |= Status::CLAMPED;
        }
        (Word::finite(neg, m, e), f)
    }

    /// Align small coefficients in a single word. Only a carry, a large
    /// scale difference or cancellation across many places needs more work.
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
            && let Some(m) = x.coeff.checked_mul(10u128.pow(gap as u32))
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
                    return self.round(Value::new(neg, Wide::from(m), y.exp), r);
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
        self.round(a.wide().sum(b.wide(), floor), r)
    }

    /// Compute an optional fused sum before applying the single rounding.
    pub(super) fn product(self, a: Word, b: Word, c: Option<Word>, r: Rounding) -> (Word, Status) {
        if c.is_none()
            && a.kind == Kind::Finite
            && b.kind == Kind::Finite
            && let Some(m) = a.coeff.checked_mul(b.coeff)
        {
            let e = a.exp + b.exp;
            let neg = a.neg ^ b.neg;
            if e >= 1 - self.emax && e <= self.etop() && m < 10u128.pow(self.p as u32) {
                return (Word::finite(neg, m, e), Status::EMPTY);
            }
            return self.round(Value::new(neg, Wide::from(m), e), r);
        }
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
        let mut v = Value::product(a, b);
        if let Some(c) = c {
            if c.kind == Kind::Infinite {
                return (c, Status::EMPTY);
            }
            v = v.sum(c.wide(), r == Rounding::Floor);
        }
        self.round(v, r)
    }

    /// Divide with the preferred exponent of an exact quotient.
    pub(super) fn divide(self, a: Word, b: Word, r: Rounding) -> (Word, Status) {
        if let Some(z) = nan(&[a, b]) {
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
            return self.round(Value::new(neg, Wide::ZERO, a.exp - b.exp), r);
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
                return self.round(Value::new(neg, Wide::from(q), e), r);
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
        }
        self.round(Value::quotient(a, b, self.p as i64), r)
    }

    /// A truncating quotient must fit in p digits. Checking its order
    /// first bounds both alignment shifts even at opposite exponent limits.
    pub(super) fn remainder(self, a: Word, b: Word) -> Word {
        if let Some(z) = nan(&[a, b]) {
            return z.0;
        }
        if a.kind == Kind::Infinite {
            return INVALID.0;
        }
        if b.kind == Kind::Infinite {
            return a;
        }
        if b.coeff == 0 {
            return INVALID.0;
        }
        let e = a.exp.min(b.exp);
        if a.coeff == 0 {
            return Word::finite(a.neg, 0, e);
        }
        let delta = a.wide().adjusted() - b.wide().adjusted();
        if delta > self.p as i64 {
            return INVALID.0;
        }
        if delta < 0 {
            return self
                .round(
                    a.wide().sum(Word::finite(a.neg, 0, e).wide(), false),
                    Rounding::HalfEven,
                )
                .0;
        }
        let (q, m) = (Wide::from(a.coeff) * ten((a.exp - e) as usize))
            .div_rem(Wide::from(b.coeff) * ten((b.exp - e) as usize));
        if q >= ten(self.p) {
            return INVALID.0;
        }
        Word::finite(a.neg, m.wrapping_to(), e)
    }

    /// A nonzero interchange square root is always normal. For the
    /// smaller formats the scaled radicand fits in 128 bits. For an
    /// integer root q, the midpoint is q² + q + 1/4, so no tie occurs.
    #[inline]
    pub(super) fn sqrt(self, x: Word) -> Word {
        if x.kind >= Kind::Quiet {
            return Word {
                kind: Kind::Quiet,
                ..x
            };
        }
        let e = x.exp.div_euclid(2);
        if x.kind == Kind::Finite && x.coeff == 0 {
            return Word::finite(x.neg, 0, e);
        }
        if x.neg {
            return INVALID.0;
        }
        if x.kind == Kind::Infinite {
            return x;
        }
        let m = x.coeff * if x.exp % 2 != 0 { 10 } else { 1 };
        let root = m.isqrt();
        if root * root == m {
            return Word::finite(false, root, e);
        }
        if self.p <= 16 {
            let shift = self.p as u32 - 1 - root.ilog10();
            let scaled = m * 10u128.pow(shift * 2);
            let q = scaled.isqrt();
            let z = q + u128::from(scaled - q * q > q);
            return Word::finite(false, z, e - i64::from(shift));
        }
        self.round(x.wide().sqrt(self.p as i64), Rounding::HalfEven)
            .0
    }
}
