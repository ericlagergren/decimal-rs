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

/// Share special-value precedence and comparison between coefficient widths.
macro_rules! product_ops {
    ($word:ident, $format:ident) => {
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

        /// A product containing a zero and an infinity is always invalid.
        const fn invalid_pair(a: $word, b: $word) -> bool {
            matches!((a.kind, b.kind), (Kind::Infinite, Kind::Finite)) && b.wide().m.bit_len() == 0
        }

        /// Only the infinity sign matters once at least one product is infinite.
        const fn classify(a: $word, b: $word) -> $word {
            if matches!(a.kind, Kind::Infinite) || matches!(b.kind, Kind::Infinite) {
                $word::special(a.neg ^ b.neg, Kind::Infinite)
            } else {
                $word::finite(false, 0, 0)
            }
        }

        /// Handle nonfinite operands before changing the sign for subtraction.
        const fn special_pair(
            [a, b, c, d]: [$word; 4],
        ) -> Option<Result<($word, $word), ($word, Status)>> {
            if matches!(
                (a.kind, b.kind, c.kind, d.kind),
                (Kind::Finite, Kind::Finite, Kind::Finite, Kind::Finite)
            ) {
                return None;
            }
            if invalid_pair(a, b) || invalid_pair(b, a) || invalid_pair(c, d) || invalid_pair(d, c)
            {
                return Some(Err(INVALID));
            }
            if let Some(n) = nan(&[a, b, c, d]) {
                return Some(Err(n));
            }
            Some(Ok((classify(a, b), classify(c, d))))
        }

        /// Combine two non-NaNs when at least one of them is infinite.
        const fn infinite_sum(a: $word, mut b: $word, sub: bool) -> ($word, Status) {
            b.neg ^= sub;
            if matches!(a.kind, Kind::Infinite) {
                if matches!(b.kind, Kind::Infinite) && a.neg != b.neg {
                    return INVALID;
                }
                (a, Status::EMPTY)
            } else {
                (b, Status::EMPTY)
            }
        }

        /// Compare before rounding, including products outside the format range.
        impl $format {
            pub(super) const fn compare_products(
                self,
                [a, b, c, mut d]: [$word; 4],
            ) -> Option<Ordering> {
                if let Some(pair) = special_pair([a, b, c, d]) {
                    let Ok((x, y)) = pair else { return None };
                    let left = matches!(x.kind, Kind::Infinite);
                    let right = matches!(y.kind, Kind::Infinite);
                    return Some(if left && right && x.neg == y.neg {
                        Ordering::Equal
                    } else if (left && x.neg) || (right && !y.neg) {
                        Ordering::Less
                    } else {
                        Ordering::Greater
                    });
                }
                d.neg = !d.neg;
                Some(self.product_sum(a, b, c, d, false).compare_zero())
            }

            /// Evaluate exact operands without relying on runtime fast paths.
            pub(super) const fn const_sum(
                self,
                a: $word,
                mut b: $word,
                sub: bool,
                r: Rounding,
            ) -> ($word, Status) {
                if !matches!((a.kind, b.kind), (Kind::Finite, Kind::Finite)) {
                    if let Some(z) = nan(&[a, b]) {
                        return z;
                    }
                    return infinite_sum(a, b, sub);
                }
                b.neg ^= sub;
                self.round(a.wide().sum(b.wide(), matches!(r, Rounding::Floor)), r)
            }

            /// Preserve invalid-product and signaling-NaN precedence for both widths.
            pub(super) const fn const_product(
                self,
                a: $word,
                b: $word,
                c: Option<$word>,
                r: Rounding,
            ) -> ($word, Status) {
                if invalid_pair(a, b) || invalid_pair(b, a) {
                    return INVALID;
                }
                let third = match c {
                    Some(z) => z,
                    None => a,
                };
                if let Some(z) = nan(&[a, b, third]) {
                    return z;
                }
                if matches!(a.kind, Kind::Infinite) || matches!(b.kind, Kind::Infinite) {
                    let neg = a.neg ^ b.neg;
                    if let Some(z) = c
                        && matches!(z.kind, Kind::Infinite)
                        && z.neg != neg
                    {
                        return INVALID;
                    }
                    return ($word::special(neg, Kind::Infinite), Status::EMPTY);
                }
                if let Some(z) = c
                    && matches!(z.kind, Kind::Infinite)
                {
                    return (z, Status::EMPTY);
                }
                self.round_product(a, b, c, r)
            }

            /// Truncating remainder with the IEEE integral-quotient precision bound.
            pub(super) const fn const_remainder(
                self,
                a: $word,
                b: $word,
                p: usize,
                r: Rounding,
            ) -> ($word, Status) {
                if let Some(z) = nan(&[a, b]) {
                    return z;
                }
                if matches!(a.kind, Kind::Infinite) {
                    return INVALID;
                }
                if matches!(b.kind, Kind::Infinite) {
                    return self.round(a.wide(), r);
                }
                let (x, y) = (a.wide(), b.wide());
                if y.exact_zero() {
                    return if x.exact_zero() {
                        (
                            INVALID.0,
                            Status(INVALID.1.0 | Status::DIVISION_UNDEFINED.0),
                        )
                    } else {
                        INVALID
                    };
                }
                let e = if x.e < y.e { x.e } else { y.e };
                if x.exact_zero() {
                    return ($word::finite(x.neg, 0, e), Status::EMPTY);
                }
                let delta = x.adjusted() - y.adjusted();
                if delta < 0 {
                    return self.round(x.sum($word::finite(x.neg, 0, e).wide(), false), r);
                }
                if delta <= p as i64
                    && let (Ok(q), Ok(m)) = crate::integer::truncating(x, y)
                    && crate::bounded::digits(q.m) <= p as i64
                {
                    return self.round(m, r);
                }
                (
                    INVALID.0,
                    Status(INVALID.1.0 | Status::DIVISION_IMPOSSIBLE.0),
                )
            }

            /// Handle both products' special cases before changing a sign.
            pub(super) const fn products(
                self,
                [a, b, c, mut d]: [$word; 4],
                sub: bool,
                r: Rounding,
            ) -> ($word, Status) {
                if let Some(pair) = special_pair([a, b, c, d]) {
                    return match pair {
                        Err(z) => z,
                        Ok((x, y)) => infinite_sum(x, y, sub),
                    };
                }
                d.neg ^= sub;
                self.round_products(a, b, c, d, r)
            }
        }
    };
}
pub(super) use product_ops;
product_ops!(Word, Format);

impl Format {
    /// Compare the compact products before any rounding.
    const fn product_sum(self, a: Word, b: Word, c: Word, d: Word, floor: bool) -> Value {
        Value::products(a, b, c, d, floor)
    }

    /// Align coefficients in one word when the exponent gap permits it.
    #[inline]
    pub(super) fn add(self, a: Word, mut b: Word, sub: bool, r: Rounding) -> (Word, Status) {
        if a.kind != Kind::Finite || b.kind != Kind::Finite {
            if let Some(z) = nan(&[a, b]) {
                return z;
            }
            return infinite_sum(a, b, sub);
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
            // The smaller formats fit two u64 factors by construction.
            // On x86-64 a single widening multiply also pays off for
            // short decimal128. On Neoverse the extra guard costs more
            // than it saves. Two nonzero high limbs always overflow u128.
            let small = if self.p <= 16 {
                Some(a.coeff * b.coeff)
            } else if cfg!(target_arch = "x86_64")
                && c.is_none()
                && (a.coeff | b.coeff) <= u128::from(u64::MAX)
            {
                Some(u128::from(a.coeff as u64) * u128::from(b.coeff as u64))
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
                    if self.p == 34
                        && small.is_none()
                        && let Some(z) = self.fused128(a, b, addend, r)
                    {
                        return z;
                    }
                    return self.round_product(a, b, c, r);
                }
                return self.const_product(a, b, c, r);
            }
            // Keep the exact path inline. Once the width is known, pass only
            // the operands needed for that reduction across the call boundary.
            let Some(m) = small else {
                return self.wide_product(a, b, r);
            };
            if e >= 1 - self.emax && e <= self.etop() && m < 10u128.pow(self.p as u32) {
                return (Word::finite(neg, m, e), Status::EMPTY);
            }
            return self.compact_product(neg, m, e, r);
        }
        self.const_product(a, b, c, r)
    }

    /// Reduce a compact product outside the exact return bounds.
    #[inline(never)]
    fn compact_product(self, neg: bool, m: u128, e: i64, r: Rounding) -> (Word, Status) {
        if let Some(z) = self.reduce_compact(neg, m, e, r) {
            return z;
        }
        self.round_exact(neg, m, e, r)
    }

    /// Guarded division for constant expressions, without runtime dispatch.
    pub(super) const fn const_divide(self, a: Word, b: Word, r: Rounding) -> (Word, Status) {
        if let Some(z) = self.division_special(a, b, r) {
            return z;
        }
        self.round_quotient(a, b, r)
    }

    /// Divide with the preferred exponent of an exact quotient.
    /// Specialize the width before entering either coefficient kernel.
    #[inline(always)]
    pub(super) fn divide(self, a: Word, b: Word, r: Rounding) -> (Word, Status) {
        if self.p == 34 {
            return self.division_dispatch(
                a,
                b,
                r,
                cfg!(target_arch = "aarch64"),
                &crate::bounded::compact::POW10,
            );
        }
        if let Some(z) = self.division_special(a, b, r) {
            return z;
        }
        let neg = a.neg ^ b.neg;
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
                return self.round_inexact(neg, e, q, rem, b.coeff, r);
            }
            // Underflow may require dropping more places. Defer the
            // only rounding until the final quantum has been chosen.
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
    pub(super) const fn sqrt(self, x: Word, r: Rounding) -> (Word, Status) {
        if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
            return (
                Word {
                    kind: Kind::Quiet,
                    ..x
                },
                if matches!(x.kind, Kind::Signaling) {
                    Status::INVALID_OPERATION
                } else {
                    Status::EMPTY
                },
            );
        }
        let e = x.exp.div_euclid(2);
        if matches!(x.kind, Kind::Finite) && x.coeff == 0 {
            return (Word::finite(x.neg, 0, e), Status::EMPTY);
        }
        if x.neg {
            return INVALID;
        }
        if matches!(x.kind, Kind::Infinite) {
            return (x, Status::EMPTY);
        }
        let m = x.coeff * if x.exp % 2 != 0 { 10 } else { 1 };
        let root = m.isqrt();
        if root * root == m {
            return (Word::finite(false, root, e), Status::EMPTY);
        }
        // The specialized 128-bit root requires a 67- or 68-digit radicand.
        if self.p == 25 {
            return self.round(x.wide().sqrt(25), r);
        }
        let shift = self.p as u32 - 1 - root.ilog10();
        let (q, rem) = if self.p <= 16 {
            let scaled = m * 10u128.pow(shift * 2);
            let q = scaled.isqrt();
            (q, scaled - q * q)
        } else {
            super::coefficient::sqrt128(m, shift as usize)
        };
        // At the top of the decade the radicand is at most
        // 10^(2p) - 10^p, just below the final midpoint squared.
        // Only directed rounding can carry into the next decade.
        let mut exp = e - shift as i64;
        let flags = Status(Status::ROUNDED.0 | Status::INEXACT.0);
        if matches!(r, Rounding::HalfEven) {
            return (Word::finite(false, q + (rem > q) as u128, exp), flags);
        }
        let half = if rem > q {
            Ordering::Greater
        } else {
            Ordering::Less
        };
        let mut z = q + r.increment(false, (q % 10) as u8, half) as u128;
        if z == 10u128.pow(self.p as u32) {
            z /= 10;
            exp += 1;
        }
        (Word::finite(false, z, exp), flags)
    }

    /// Set a quantum without double rounding. Quantize can signal
    /// Subnormal but never Underflow.
    pub(super) const fn quantize(self, x: Word, scale: i64, r: Rounding) -> (Word, Status) {
        if let Some(z) = nan(&[x]) {
            return z;
        }
        let e = scale.saturating_neg();
        if matches!(x.kind, Kind::Infinite) || e < self.etiny() || e > self.emax {
            return INVALID;
        }
        if x.coeff == 0 {
            return self.round(Value::new(x.neg, Wide::ZERO, e), r);
        }
        if x.exp + x.coeff.ilog10() as i64 - e >= self.p as i64 {
            return INVALID;
        }
        let (v, lost) = if e <= x.exp {
            (
                Value::new(
                    x.neg,
                    crate::integer::extend(x.coeff * 10u128.pow((x.exp - e) as u32)),
                    e,
                ),
                false,
            )
        } else {
            let (m, lost) = crate::round::rounded_cut(x.wide(), e - x.exp, r);
            (Value::new(x.neg, m, e), lost)
        };
        if crate::bounded::digits(v.m) > self.p as i64
            || (v.m.bit_len() != 0 && v.adjusted() > self.emax)
        {
            return INVALID;
        }
        let (z, mut flags) = self.round(v, r);
        if e > x.exp {
            flags.0 |= Status::ROUNDED.0;
        }
        if lost {
            flags.0 |= Status::INEXACT.0;
        }
        (z, flags)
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
        match crate::order::compare(x.wide(), x.kind, y.wide(), y.kind, false) {
            Ordering::Equal => Word { neg: y.neg, ..x },
            order => self.next(x, matches!(order, Ordering::Greater)),
        }
    }
}
