//! Exact arbitrary-precision accumulation with a single context finish.
//!
//! Terms far apart in magnitude stay in separate bins. A rounded result
//! needs only a window of leading digits and the sign of everything below
//! it, so a wide exponent span costs no more than the digits supplied.

use alloc::{collections::BTreeMap, vec::Vec};
use core::{borrow::Borrow, cmp::Ordering};

use super::Rounded;
use crate::{
    BigInt, Context, ConversionError, Decimal, ExactDivisionError, MAX_EXPONENT, MAX_PRECISION,
    Rounding, Small, coeff::ten,
};

/// Exponents sharing one bin. Aligning inside a bin adds fewer places.
const WIDTH: i64 = 1024;

/// Sum of the terms whose exponents fall in one interval.
#[derive(Debug)]
struct Bin {
    /// Signed coefficient.
    n: BigInt,
    /// Finest exponent of its terms.
    e: i64,
    /// Greatest adjusted exponent of its terms, before any cancellation.
    high: i64,
}

impl Bin {
    /// No terms.
    const EMPTY: Self = Self {
        n: BigInt::ZERO,
        e: 0,
        high: i64::MIN,
    };

    /// Express the coefficient at an exponent no greater than its own.
    fn align(&mut self, e: i64) {
        if self.e > e {
            self.n *= BigInt::from(ten((self.e - e) as usize));
            self.e = e;
        }
    }

    /// Add a bin at the finer of the two exponents.
    fn merge(&mut self, mut b: Self) {
        if self.n == BigInt::ZERO {
            self.n = b.n;
            self.e = b.e;
        } else if b.n != BigInt::ZERO {
            let e = self.e.min(b.e);
            self.align(e);
            b.align(e);
            self.n += b.n;
        }
        self.high = self.high.max(b.high);
    }

    /// Greatest adjusted exponent the coefficient can have. The upper
    /// estimate of its digit count is at most one too large.
    fn top(&self) -> i64 {
        self.e + ((u128::from(self.n.bits()) * 84_732_411_018_728) >> 48) as i64
    }
}

/// Exact signed sum with a separately tracked preferred exponent.
#[derive(Debug)]
pub(crate) struct Total {
    /// Bin of the latest term, kept out of the map for repeated scales.
    near: Bin,
    /// Key of the latest bin.
    key: i64,
    /// Remaining bins in increasing exponent order.
    far: BTreeMap<i64, Bin>,
    /// Common exponent of an exact result.
    e: i64,
    /// Greatest input place, independent of cancellation or order.
    high: i64,
    /// Sign mask includes signed zeros.
    signs: u8,
    /// Number of terms.
    count: u64,
}

impl Total {
    /// Start before the first term.
    pub(crate) const fn new() -> Self {
        Self {
            near: Bin::EMPTY,
            key: 0,
            far: BTreeMap::new(),
            e: i64::MAX,
            high: i64::MIN,
            signs: 0,
            count: 0,
        }
    }

    /// Whether every partial sum including this term fits exactly in an
    /// unlimited context. Reserve the carries of all terms counted so far.
    pub(crate) fn accepts(&self, x: &Decimal) -> bool {
        let limit = MAX_EXPONENT - MAX_PRECISION as i64;
        x.is_finite()
            && x.exp >= -limit
            && x.adjusted() <= limit
            && self.high.max(x.adjusted()) - self.e.min(x.exp) < MAX_PRECISION as i64 - 24
    }

    /// Add one unrounded term. Check the expansion before narrowing to usize.
    pub(crate) fn push(&mut self, x: &Decimal) -> Result<(), ConversionError> {
        if !x.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        let adjusted = x.adjusted();
        self.signs |= if x.neg { 2 } else { 1 };
        self.e = self.e.min(x.exp);
        self.high = self.high.max(adjusted);
        self.count += 1;
        if self.high - self.e >= MAX_PRECISION as i64 {
            return Err(ConversionError::Range);
        }
        if x.is_zero() {
            return Ok(());
        }
        // Center a bin on zero so that whole numbers and fractions meet.
        let key = (x.exp + WIDTH / 2).div_euclid(WIDTH);
        if key != self.key {
            let next = self.far.remove(&key).unwrap_or(Bin::EMPTY);
            let last = core::mem::replace(&mut self.near, next);
            let old = core::mem::replace(&mut self.key, key);
            if last.n != BigInt::ZERO {
                self.far.insert(old, last);
            }
        }
        if self.near.n == BigInt::ZERO {
            self.near.e = x.exp;
        }
        self.near.align(x.exp);
        let m = BigInt::from(x.coeff.scale((x.exp - self.near.e) as usize).big());
        if x.neg {
            self.near.n -= m;
        } else {
            self.near.n += m;
        }
        self.near.high = self.near.high.max(adjusted);
        Ok(())
    }

    /// Bins in increasing order, omitting complete cancellation. Raise each
    /// high place to cover every lower bin, whose coefficients can be longer.
    fn bins(&mut self) -> Vec<Bin> {
        let near = core::mem::replace(&mut self.near, Bin::EMPTY);
        self.far.insert(self.key, near);
        let mut high = i64::MIN;
        core::mem::take(&mut self.far)
            .into_values()
            .filter(|b| b.n != BigInt::ZERO)
            .map(|mut b| {
                high = high.max(b.high);
                b.high = high;
                b
            })
            .collect()
    }

    /// Balanced merging keeps the large products few and equally sized.
    fn join(mut bins: Vec<Bin>) -> Option<Bin> {
        if bins.len() > 1 {
            let high = bins.split_off(bins.len() / 2);
            let mut sum = Self::join(high)?;
            sum.merge(Self::join(bins)?);
            return Some(sum);
        }
        bins.pop()
    }

    /// Return the exact sum at the finest input exponent. Resolve the sign
    /// only after complete cancellation.
    pub(crate) fn finish(mut self, mode: Rounding) -> Decimal {
        if self.signs == 0 {
            return Decimal::ZERO;
        }
        // Nearby scales never leave the first bin.
        let sum = if self.far.is_empty() {
            Some(core::mem::replace(&mut self.near, Bin::EMPTY))
        } else {
            Self::join(self.bins())
        };
        let Some(mut sum) = sum else {
            return self.zero(mode);
        };
        sum.align(self.e);
        self.pack(sum.n, self.e, mode)
    }

    /// As `finish`, for a caller that will round to fewer than `keep` digits.
    ///
    /// A longer sum may instead return at least `keep` leading digits. If
    /// the discarded tail is nonzero then two more digits place the value
    /// strictly inside the interval that contains the exact sum, on the
    /// correct side of the last retained digit. No boundary with fewer
    /// than `keep` digits lies in that interval. The exponent keeps the
    /// parity of the finest input so a square root can halve it.
    pub(crate) fn leading(mut self, keep: usize, mode: Rounding) -> Decimal {
        let keep = keep as i64;
        if self.signs == 0 {
            return Decimal::ZERO;
        }
        if self.high - self.e < keep.saturating_add(2 * WIDTH) {
            return self.finish(mode);
        }
        // Each bin is below count*10^(high+1), as is a sum of bins.
        let carry = i64::from(self.count.ilog10()) + 2;
        let mut bins = self.bins();
        let Some(mut sum) = bins.pop() else {
            return self.zero(mode);
        };
        loop {
            // Leave at least keep digits above the cut, whatever the
            // estimate of the leading digit and a borrow remove.
            let cut = (sum.top() - keep - 4).max(self.e);
            let cut = cut - (cut - self.e).rem_euclid(2);
            let apart = bins.last().is_none_or(|b| b.high + carry <= cut.min(sum.e));
            if sum.n != BigInt::ZERO && apart {
                let (sign, e) = (Self::tail(bins, carry), sum.e.min(cut));
                sum.align(e);
                return if sign.is_eq() {
                    self.pack(sum.n, e, mode)
                } else {
                    self.pack(sum.n * 100 + sign as i8, e - 2, mode)
                };
            }
            let Some(next) = bins.pop() else {
                return self.zero(mode);
            };
            sum.merge(next);
        }
    }

    /// Sign of a sum of bins, aligning only those that may cancel.
    fn tail(mut bins: Vec<Bin>, carry: i64) -> Ordering {
        let Some(mut sum) = bins.pop() else {
            return Ordering::Equal;
        };
        loop {
            let apart = bins.last().is_none_or(|b| b.high + carry <= sum.e);
            if sum.n != BigInt::ZERO && apart {
                return sum.n.cmp(&BigInt::ZERO);
            }
            let Some(next) = bins.pop() else {
                return Ordering::Equal;
            };
            sum.merge(next);
        }
    }

    /// Restore an unsigned coefficient.
    fn pack(&self, n: BigInt, e: i64, mode: Rounding) -> Decimal {
        if n == BigInt::ZERO {
            return self.zero(mode);
        }
        Decimal::raw(n < BigInt::ZERO, n.into_parts().1.into(), e)
    }

    /// Negative zero needs only negative terms or floor cancellation.
    fn zero(&self, mode: Rounding) -> Decimal {
        let neg = self.signs == 2 || (self.signs == 3 && mode == Rounding::Floor);
        Decimal::raw(neg, Small(0), self.e)
    }
}

/// Sum in order with the result of repeated exact addition.
pub(crate) fn sum<T: Borrow<Decimal>>(terms: impl IntoIterator<Item = T>) -> Decimal {
    let mut terms = terms.into_iter();
    let Some(first) = terms.next() else {
        return Decimal::ZERO;
    };
    let mut sum = first.borrow().clone();
    while let Some(x) = terms.next() {
        let x = x.borrow();
        if sum.exp.abs_diff(x.exp) >= WIDTH as u64 {
            return sparse(sum, x, terms);
        }
        sum = &sum + x;
    }
    sum
}

/// Continue a sum from its first gap between scales.
///
/// The gap would make every later addition as long as itself. Hold the
/// terms apart until the end, or until one no longer fits the precision of
/// an exact context and addition must decide the result.
fn sparse<T: Borrow<Decimal>>(
    mut sum: Decimal,
    x: &Decimal,
    terms: impl Iterator<Item = T>,
) -> Decimal {
    let mode = Context::UNLIMITED.rounding;
    let mut total = Total::new();
    let mut add = |sum: &mut Decimal, x: &Decimal| {
        if total.signs == 0 && total.accepts(sum) && total.push(sum).is_err() {
            total = Total::new();
        }
        if total.signs == 0 || !total.accepts(x) || total.push(x).is_err() {
            if total.signs != 0 {
                *sum = core::mem::replace(&mut total, Total::new()).finish(mode);
            }
            *sum = &*sum + x;
        }
    };
    add(&mut sum, x);
    for x in terms {
        add(&mut sum, x.borrow());
    }
    if total.signs == 0 {
        sum
    } else {
        total.finish(mode)
    }
}

/// Reject division errors before rounding, and honor exact contexts.
pub(super) fn ratio(cx: &mut Context, n: Decimal, d: Decimal) -> Result<Decimal, ConversionError> {
    if d.is_zero() {
        return Err(ConversionError::DivisionByZero);
    }
    if cx.exact {
        return n.checked_div_exact(&d).map_err(|e| match e {
            ExactDivisionError::NonTerminating => ConversionError::Inexact,
            ExactDivisionError::Limit => ConversionError::Range,
            ExactDivisionError::NonFinite => ConversionError::NonFinite,
            ExactDivisionError::DivisionByZero => ConversionError::DivisionByZero,
        });
    }
    Ok(cx.div(&n, &d))
}

impl Context {
    /// Finish a sum that will only be divided once and rounded. Multiples
    /// of the divisor by p+1 digits delimit the rounding intervals.
    pub(super) fn dividend(&self, sum: Total, divisor: &Decimal) -> Decimal {
        if self.exact {
            sum.finish(self.rounding)
        } else {
            sum.leading(self.p + divisor.precision() + 4, self.rounding)
        }
    }

    /// Arithmetic mean with an exact intermediate sum.
    ///
    /// # Errors
    ///
    /// Rejects empty or nonfinite samples, excessive exponent spans and
    /// inexact answers in an exact context.
    pub fn mean(&mut self, xs: &[Decimal]) -> Result<Decimal, ConversionError> {
        if xs.is_empty() {
            return Err(ConversionError::Invalid);
        }
        let mut total = Total::new();
        for x in xs {
            total.push(x)?;
        }
        let count = Decimal::raw(false, Small(xs.len() as u128), 0);
        let sum = self.dividend(total, &count);
        ratio(self, sum, count)
    }
}

impl Decimal {
    /// Arithmetic mean in the default context.
    ///
    /// # Errors
    ///
    /// Rejects empty or nonfinite samples and excessive exponent spans.
    pub fn mean(xs: &[Self]) -> Result<Self, ConversionError> {
        Context::DEFAULT.with_rounding(Rounding::HalfEven).mean(xs)
    }
    /// Mean with one rounding to the default context precision.
    ///
    /// # Errors
    ///
    /// Rejects empty or nonfinite samples and excessive exponent spans.
    pub fn mean_round(xs: &[Self], mode: Rounding) -> Rounded<Self> {
        let mut cx = Context::DEFAULT.with_rounding(mode);
        Ok((cx.mean(xs)?, cx.status()))
    }
    /// Exact mean up to the arithmetic precision limit.
    ///
    /// # Errors
    ///
    /// Also rejects nonterminating results.
    pub fn mean_exact(xs: &[Self]) -> Result<Self, ConversionError> {
        let mut cx = Context::UNLIMITED;
        cx.mean(xs)
    }
}

#[cfg(test)]
mod tests {
    use super::Total;
    use crate::{Context, Decimal, Rounding};

    /// Xorshift is enough to vary the shape of a sum.
    fn next(x: &mut u64) -> u64 {
        *x ^= *x << 13;
        *x ^= *x >> 7;
        *x ^= *x << 17;
        *x >> 8
    }

    #[test]
    fn leading_digits_round_like_the_complete_sum() {
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        for round in 0..4000 {
            let mut terms = Vec::new();
            for _ in 0..1 + next(&mut seed) % 8 {
                let digits = [1u128, 9, 10, 5, 50, 95, 999, 10u128.pow(30) - 1];
                let n = digits.get((next(&mut seed) % 8) as usize).unwrap();
                let scales = [0, 3000, -3000, 40, 5];
                let e = scales.get((next(&mut seed) % 5) as usize).unwrap();
                let x = Decimal::raw(
                    next(&mut seed).is_multiple_of(2),
                    crate::Small(*n),
                    e + (next(&mut seed) % 9) as i64,
                );
                // Cancel some of the leading terms completely.
                if next(&mut seed).is_multiple_of(3) {
                    terms.push(-&x);
                }
                terms.push(x);
            }
            let p = 1 + (round % 30);
            for mode in [Rounding::HalfEven, Rounding::Floor, Rounding::Up] {
                let mut x = Context::new(p).unwrap().with_rounding(mode);
                let mut y = x;
                let (mut a, mut b) = (Total::new(), Total::new());
                for x in &terms {
                    a.push(x).unwrap();
                    b.push(x).unwrap();
                }
                let (full, head) = (a.finish(mode), b.leading(p + 1, mode));
                let (full, head) = (x.finish(full, false), y.finish(head, false));
                assert!(full.total_cmp(&head).is_eq(), "{terms:?} p={p} {mode:?}");
                assert_eq!(x.status(), y.status());
            }
        }
    }
}
