//! Functions of operands with many more digits than the result.
//!
//! A long operand rarely needs all its digits. Evaluate at a short working
//! precision, bound the error and accept the result only when both ends of
//! the interval round alike. Otherwise repeat with more digits, up to the
//! cost of the direct evaluation, which remains the fallback.

use num_traits::Signed;

use super::{Reduced, Work, trig::Trig};
use crate::{BigInt, Context, Decimal, Status, elementary::Trig as Component};

/// Smallest operand length that can repay a separate short evaluation.
const LONG: usize = 256;

impl Context {
    /// Round both ends of an interval with fresh flags. Reject any difference
    /// in sign, last digit, quantum or status. Never leak speculative flags.
    pub(super) fn enclosed(&mut self, lo: Decimal, hi: Decimal, nearest: bool) -> Option<Decimal> {
        let mut a = *self;
        a.clear_status();
        let mut b = a;
        let lo = a.approximate(lo, nearest);
        let hi = b.approximate(hi, nearest);
        if lo.neg != hi.neg
            || lo.kind != hi.kind
            || lo.exp != hi.exp
            || lo.coeff != hi.coeff
            || a.flags != b.flags
        {
            return None;
        }
        self.flags |= a.flags;
        Some(lo)
    }

    /// Whether a rounded function can save work on this operand.
    fn is_long(&self, x: &Decimal) -> bool {
        !self.exact && x.is_finite() && x.precision() >= self.p.saturating_mul(2).max(LONG)
    }

    /// Double the guard digits until the interval is decisive. Give up when
    /// the direct evaluation would need no more digits, or when the last
    /// attempt allowed by the work limit fails. The evaluation returns the
    /// approximation and its error in units of the workspace.
    fn refine(
        &mut self,
        x: &Decimal,
        places: usize,
        nearest: bool,
        mut f: impl FnMut(&Work) -> Option<(Decimal, BigInt)>,
    ) -> Option<Decimal> {
        let mut guard = 64;
        loop {
            let digits = self.p.checked_add(places)?.checked_add(guard)?;
            if digits > 100_000 || guard > x.precision() {
                return None;
            }
            if let Some((v, error)) = f(&Work::new(digits)) {
                let n = BigInt::from(v.coeff.big());
                let end = |n: BigInt| {
                    let mut z = Decimal::from(n);
                    z.exp = v.exp;
                    z.neg ^= v.neg;
                    z
                };
                let (lo, hi) = (end(&n - &error), end(n + error));
                if let Some(z) = self.enclosed(lo, hi, nearest) {
                    return Some(z);
                }
            }
            guard *= 2;
        }
    }

    /// Logarithm of a long operand between 0.1 and 10. Elsewhere the direct
    /// evaluation already ignores the operand's length.
    pub(super) fn long_logarithm(&mut self, x: &Decimal, base10: bool) -> Option<Decimal> {
        if !self.is_long(x) || !(-1..=0).contains(&x.adjusted()) {
            return None;
        }
        let places = cancelled(x);
        self.refine(x, places, true, |w| {
            let ten = w.ln10();
            let v = w.ln(x, &ten);
            let v = if base10 { w.div(&v, &ten) } else { v };
            // The cut operand is off by one unit. Each root halves that and
            // truncates once, leaving under 4 units in the ratio. A series
            // term costs under 5 units, for at most places+2 terms. Undoing
            // the k <= 64 roots multiplies by 2^(k+1). ln(10) enters at most
            // once, and |ln(x)| <= ln(10). The sum stays below 10^26.
            Some((w.decimal(v), power(26)))
        })
    }

    /// Power of a long base between 0.1 and 10, for a positive base.
    pub(super) fn long_power(&mut self, x: &Decimal, y: &Decimal, neg: bool) -> Option<Decimal> {
        if !self.is_long(x) || !(-1..=0).contains(&x.adjusted()) {
            return None;
        }
        let whole = usize::try_from(y.adjusted().max(0)).ok()?;
        self.refine(x, whole, false, |w| {
            let ten = w.ln10();
            let t = w.mul(&w.ln(x, &ten), &w.fixed(y));
            // |y| < 10^(whole+1) scales the logarithm's error, below 4e25
            // units, and that of the quotient times ln(10). Squaring at most
            // 64 times multiplies the units lost in the series by 2^64, for
            // a result below ten.
            let error = power(whole + 30);
            // The direct evaluation has to resolve a power next to one.
            (t.abs() > error).then(|| (w.exp(&t, &ten).with_sign(neg), error))
        })
    }

    /// Circular functions and their inverses for a long operand.
    pub(super) fn long_trig(&mut self, x: &Decimal, kind: Trig) -> Option<Decimal> {
        if !self.is_long(x) {
            return None;
        }
        let adj = x.adjusted();
        let op = match kind {
            Trig::Sin => Component::Sin,
            Trig::Cos => Component::Cos,
            Trig::Tan => Component::Tan,
            Trig::Asin | Trig::Acos | Trig::Atan => {
                if kind != Trig::Acos
                    && let Some(z) = self.linear(x)
                {
                    return Some(z);
                }
                // The complement 1-|x| loses these digits, and its root half
                // as many again.
                let lost = if kind == Trig::Atan { 0 } else { cancelled(x) };
                let small = usize::try_from((-adj).max(0)).ok()?;
                return self.refine(x, 2 * lost + small, false, |w| {
                    // Each of at most 32 halvings costs under 6 units and
                    // contracts the previous error. A series term costs under
                    // 5 units, for at most places+2 terms. Doubling back
                    // multiplies by 2^32, which stays below 10^16, and
                    // Machin's formula adds under 10^7. Cutting the operand
                    // moves the complement 1-x^2 >= 10^-lost by 4 units, hence
                    // the angle by at most 4*10^(lost/2) units more.
                    Some((w.decimal(w.arc(x, kind)), power(20 + lost)))
                });
            }
        };
        if kind != Trig::Cos
            && let Some(z) = self.linear(x)
        {
            return Some(z);
        }
        let mut precision = self.p;
        while precision <= x.precision() {
            // Eight places below the working unit the lost digits move the
            // phase by far less than the error bound of the reduction.
            let cut = -x.exp - Reduced::places(precision)? as i64 - 8;
            let (coeff, exp) = if cut > 0 && cut < x.precision() as i64 {
                (x.coeff.discard(cut, false).0, x.exp + cut)
            } else {
                (x.coeff.clone(), x.exp)
            };
            if let Some(z) = Reduced::new(x.neg, &coeff.big(), exp, precision)
                .and_then(|reduced| reduced.decide(self, op))
            {
                return Some(z);
            }
            precision = precision.saturating_mul(2).max(LONG);
        }
        None
    }

    /// Odd functions of a tiny operand satisfy |f(x) - x| < |x|^3. Keep only
    /// the digits of x above that bound.
    fn linear(&mut self, x: &Decimal) -> Option<Decimal> {
        let keep = self.p.checked_add(40)?;
        // The bound 10^(3*(adj+1)) is below one unit of the last kept digit.
        if 3 * (x.adjusted() + 1) > x.adjusted() + 1 - keep as i64 {
            return None;
        }
        let cut = i64::try_from(x.precision().checked_sub(keep)?).ok()?;
        let n = BigInt::from(x.coeff.discard(cut, false).0.big());
        let end = |n: BigInt| {
            let mut z = Decimal::from(n);
            z.exp = x.exp + cut;
            z.with_sign(x.neg)
        };
        self.enclosed(end(&n - 1u8), end(n + 2u8), false)
    }
}

/// Leading digits that cancel in 1-|x|, for an operand other than one.
fn cancelled(x: &Decimal) -> usize {
    let mut c = Context::DEFAULT;
    let rest = c.sub(&Decimal::ONE, &x.abs());
    // Nearest rounding can only raise the leading place of the difference.
    // An operand of zero digits after rounding still differs from one.
    debug_assert!(!rest.is_zero() && !c.status().contains(Status::INVALID_OPERATION));
    usize::try_from(1 - rest.adjusted()).unwrap_or(0)
}

/// A power of ten in working units.
fn power(n: usize) -> BigInt {
    crate::coeff::ten(n).into()
}
