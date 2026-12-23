//! Exact arbitrary-precision accumulation with a single context finish.

use super::Rounded;
use crate::{
    BigInt, Context, ConversionError, Decimal, ExactDivisionError, MAX_PRECISION, Rounding, Small,
    coeff::ten,
};

/// Aligned signed integer with a separately tracked preferred exponent.
pub(super) struct Total {
    /// Signed coefficient.
    n: BigInt,
    /// Common exponent.
    e: i64,
    /// Greatest input place, independent of cancellation or order.
    high: i64,
    /// Sign mask includes signed zeros.
    signs: u8,
}

impl Total {
    /// Start before the first term.
    pub(super) const fn new() -> Self {
        Self {
            n: BigInt::ZERO,
            e: i64::MAX,
            high: i64::MIN,
            signs: 0,
        }
    }

    /// Add one unrounded term. Check the expansion before narrowing to usize.
    pub(super) fn push(&mut self, x: &Decimal) -> Result<(), ConversionError> {
        if !x.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if self.signs == 0 {
            self.e = x.exp;
        }
        self.signs |= if x.neg { 2 } else { 1 };
        let low = self.e.min(x.exp);
        self.high = self.high.max(x.adjusted());
        if self.high - low >= MAX_PRECISION as i64 {
            return Err(ConversionError::Range);
        }
        if self.e > low {
            self.n *= BigInt::from(ten((self.e - low) as usize));
            self.e = low;
        }
        let m = BigInt::from(x.coeff.scale((x.exp - low) as usize).big());
        if x.neg {
            self.n -= m;
        } else {
            self.n += m;
        }
        Ok(())
    }

    /// Resolve the sign only after complete cancellation.
    pub(super) fn finish(self, mode: Rounding) -> Decimal {
        if self.signs == 0 {
            return Decimal::ZERO;
        }
        let neg = self.n < BigInt::ZERO
            || (self.n == BigInt::ZERO
                && (self.signs == 2 || (self.signs == 3 && mode == Rounding::Floor)));
        Decimal::raw(neg, self.n.into_parts().1.into(), self.e)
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
        ratio(
            self,
            total.finish(self.rounding),
            Decimal::raw(false, Small(xs.len() as u128), 0),
        )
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
