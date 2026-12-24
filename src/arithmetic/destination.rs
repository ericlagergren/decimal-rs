//! Arithmetic with a caller-owned result and optional persistent workspace.

use super::{Context, Decimal, DecimalOperand, Large, RESIDUE, Rounding, Small};
use crate::coeff::Workspace;

/// Keep coefficient capacity even when an intermediate result fits inline.
/// Multiplication and division can also reuse their working storage.
/// Repeated large, equal-width products in [`Context::mul_into`] and
/// [`Context::fma_into`] may retain up to 768 KiB of transform tables
/// in addition to the result and mutable scratch.
/// Dropping the buffer or calling [`Self::into_inner`] frees spare storage.
///
/// A plain [`Decimal`] also works as a destination when only the current
/// coefficient needs to be retained.
#[derive(Debug)]
pub struct DecimalBuffer {
    /// Last result, initially positive zero.
    value: Decimal,
    /// Retained between operations, including inline results.
    work: Workspace,
}

impl Default for DecimalBuffer {
    fn default() -> Self {
        Self {
            value: Decimal::ZERO,
            work: Workspace::buffered(),
        }
    }
}

impl DecimalBuffer {
    /// Borrow the last result, or zero before the first operation.
    pub const fn value(&self) -> &Decimal {
        &self.value
    }

    /// Take the last result without copying its coefficient.
    pub fn into_inner(self) -> Decimal {
        self.value
    }
}

/// Keep the workspace private while accepting either destination type.
mod sealed {
    use super::{Decimal, DecimalBuffer, Large, Workspace};

    /// Only the library supplies storage for decimal operations.
    pub trait Sealed {
        /// Lend reusable storage for a single operation.
        fn write(&mut self, f: impl FnOnce(&mut Workspace) -> Decimal) -> &Decimal;
    }

    /// Move the old coefficient out before computing the replacement.
    fn store<'a>(
        value: &'a mut Decimal,
        work: &mut Workspace,
        f: impl FnOnce(&mut Workspace) -> Decimal,
    ) -> &'a Decimal {
        if let Large(words) = core::mem::take(value).coeff
            && words.capacity() >= work.words.capacity()
        {
            work.words = words;
        }
        *value = f(work);
        value
    }

    impl Sealed for Decimal {
        fn write(&mut self, f: impl FnOnce(&mut Workspace) -> Decimal) -> &Decimal {
            store(self, &mut Workspace::default(), f)
        }
    }

    impl Sealed for DecimalBuffer {
        fn write(&mut self, f: impl FnOnce(&mut Workspace) -> Decimal) -> &Decimal {
            store(&mut self.value, &mut self.work, f)
        }
    }
}

/// Output storage accepted by the arithmetic methods ending in `_into`.
///
/// Implemented by [`Decimal`] and [`DecimalBuffer`]. This trait is sealed.
pub trait DecimalDestination: sealed::Sealed {}
impl DecimalDestination for Decimal {}
impl DecimalDestination for DecimalBuffer {}

impl Context {
    /// Like [`Self::add`], storing the result in `out` and returning a
    /// reference to it. Reuses coefficient capacity where possible.
    /// Growth, special cases and operand conversion may still allocate.
    ///
    /// ```
    /// use decimal::{Context, Decimal, DecimalBuffer};
    /// let mut ctx = Context::new(80)?;
    /// let mut out = Decimal::ZERO;
    /// ctx.add_into(&mut out, &Decimal::ONE, &Decimal::ONE);
    /// assert_eq!(out, Decimal::from(2));
    /// let mut buf = DecimalBuffer::default();
    /// let sum = ctx.add_into(&mut buf, &out, &Decimal::ONE);
    /// assert_eq!(sum, &Decimal::from(3));
    /// # Ok::<(), decimal::InvalidContext>(())
    /// ```
    pub fn add_into<'a>(
        &mut self,
        out: &'a mut impl DecimalDestination,
        x: &impl DecimalOperand,
        y: &impl DecimalOperand,
    ) -> &'a Decimal {
        out.write(|work| self.sum_into(work, &x.as_decimal(), &y.as_decimal(), false))
    }

    /// Like [`Self::sub`], reusing the destination as in [`Self::add_into`].
    pub fn sub_into<'a>(
        &mut self,
        out: &'a mut impl DecimalDestination,
        x: &impl DecimalOperand,
        y: &impl DecimalOperand,
    ) -> &'a Decimal {
        out.write(|work| self.sum_into(work, &x.as_decimal(), &y.as_decimal(), true))
    }

    /// Choose the same short alignment as the returning operation. Beyond
    /// the precision window let the normal path bound any exponent gap.
    fn sum_into(
        &mut self,
        work: &mut Workspace,
        x: &Decimal,
        y: &Decimal,
        subtract: bool,
    ) -> Decimal {
        let gap = x.exp - y.exp;
        if !x.is_finite() || !y.is_finite() || gap.unsigned_abs() > self.p as u64 + 1 {
            return self.sum(x, y, subtract);
        }
        let ys = y.neg ^ subtract;
        if gap != 0 {
            let (a, b, neg) = if gap > 0 { (x, y, x.neg) } else { (y, x, ys) };
            if let Some(z) = self.sum_at_precision(a, b, neg, x.neg != ys, &mut work.words) {
                return z;
            }
        }
        if let (Small(a), Small(b)) = (&x.coeff, &y.coeff)
            && (gap == 0 && (x.neg != ys || a.checked_add(*b).is_some())
                || gap != 0
                    && x.precision().max(y.precision()) + (gap.unsigned_abs() as usize) < 38)
        {
            return self.sum(x, y, subtract);
        }
        let (coeff, reversed) = work.sum(&x.coeff, &y.coeff, gap, x.neg != ys);
        let neg = if x.neg != ys && coeff == Small(0) {
            self.rounding == Rounding::Floor
        } else {
            x.neg ^ reversed
        };
        self.finish_into(
            Decimal::raw(neg, coeff, x.exp.min(y.exp)),
            false,
            &mut work.words,
        )
    }

    /// Like [`Self::mul`], reusing the destination as in [`Self::add_into`].
    pub fn mul_into<'a>(
        &mut self,
        out: &'a mut impl DecimalDestination,
        x: &impl DecimalOperand,
        y: &impl DecimalOperand,
    ) -> &'a Decimal {
        out.write(|work| {
            let (x, y) = (&*x.as_decimal(), &*y.as_decimal());
            if !x.is_finite()
                || !y.is_finite()
                || Self::inline_product(x, y)
                // The short binary product kernel returns an inline result.
                || (self.p <= 38 && matches!((&x.coeff, &y.coeff), (Small(_), Small(_))))
                || x.is_zero()
                || y.is_zero()
            {
                return self.multiply(x, y);
            }
            let q = work.product(&x.coeff, &y.coeff);
            self.finish_into(
                Decimal::raw(x.neg ^ y.neg, q, x.exp + y.exp),
                false,
                &mut work.words,
            )
        })
    }

    /// Like [`Self::fma`], accumulating into the exact product before
    /// the single rounding step.
    pub fn fma_into<'a>(
        &mut self,
        out: &'a mut impl DecimalDestination,
        x: &impl DecimalOperand,
        y: &impl DecimalOperand,
        z: &impl DecimalOperand,
    ) -> &'a Decimal {
        out.write(|work| {
            let (x, y, z) = (&*x.as_decimal(), &*y.as_decimal(), &*z.as_decimal());
            let exp = x.exp + y.exp;
            let gap = exp - z.exp;
            if !x.is_finite()
                || !y.is_finite()
                || !z.is_finite()
                || (self.p <= 38
                    && matches!(
                        (&x.coeff, &y.coeff, &z.coeff),
                        (Small(_), Small(_), Small(_))
                    ))
                || gap.unsigned_abs() > self.p as u64 + 1
            {
                return self.fused(x, y, z);
            }
            let sign = x.neg ^ y.neg;
            if Self::inline_product(x, y) || x.is_zero() || y.is_zero() {
                let product = self.product(x, y);
                return self.sum_into(work, &product, z, false);
            }
            let (coeff, reversed) = work.fused(&x.coeff, &y.coeff, &z.coeff, gap, sign != z.neg);
            let neg = if coeff == Small(0) {
                self.rounding == Rounding::Floor
            } else {
                sign ^ reversed
            };
            self.finish_into(
                Decimal::raw(neg, coeff, exp.min(z.exp)),
                false,
                &mut work.words,
            )
        })
    }

    /// Like [`Self::div`], reusing the destination as in [`Self::add_into`].
    pub fn div_into<'a>(
        &mut self,
        out: &'a mut impl DecimalDestination,
        x: &impl DecimalOperand,
        y: &impl DecimalOperand,
    ) -> &'a Decimal {
        out.write(|work| {
            let (x, y) = (&*x.as_decimal(), &*y.as_decimal());
            if self.exact
                || !x.is_finite()
                || !y.is_finite()
                || x.is_zero()
                || y.is_zero()
                || self.few_blocks(x, y)
            {
                return self.divide(x, y);
            }
            let mut exp = x.exp - y.exp;
            let neg = x.neg ^ y.neg;
            if y.coeff == Small(1) {
                let q = work.copy(&x.coeff);
                return self.finish_into(Decimal::raw(neg, q, exp), false, &mut work.words);
            }
            // Preserve cheap terminating quotients in wide contexts.
            if self.p > x.precision() + y.precision() {
                if let Some(q) = Self::simple_quotient(x, y) {
                    return self.finish(q, false);
                }
                // Reuse the exact-quotient probe before scaling a large dividend.
                if matches!(y.coeff, Large(_)) && self.p >= 128 && x.coeff >= y.coeff {
                    return self.divide(x, y);
                }
            }
            let shift = self.p as i64 + 1 + y.precision() as i64 - x.precision() as i64;
            let (q, sticky, removed) = work.quotient(&x.coeff, &y.coeff, shift);
            exp += removed as i64 - shift;
            self.finish_into(Decimal::raw(neg, q, exp), sticky, &mut work.words)
        })
    }

    /// Like [`Self::rem`], reusing the destination as in [`Self::add_into`].
    pub fn rem_into<'a>(
        &mut self,
        out: &'a mut impl DecimalDestination,
        x: &impl DecimalOperand,
        y: &impl DecimalOperand,
    ) -> &'a Decimal {
        out.write(|work| {
            let (x, y) = (&*x.as_decimal(), &*y.as_decimal());
            let gap = x.exp - y.exp;
            let delta = x.adjusted() - y.adjusted();
            if !x.is_finite()
                || !y.is_finite()
                || x.is_zero()
                || y.is_zero()
                || gap >= RESIDUE
                || delta >= self.p as i64
                || (matches!((&x.coeff, &y.coeff), (Small(_), Small(_))) && gap == 0)
            {
                return self.remainder(x, y, false);
            }
            let r = if delta < 0 && gap <= 0 {
                work.copy(&x.coeff)
            } else {
                work.remainder(&x.coeff, &y.coeff, gap)
            };
            self.finish_into(
                Decimal::raw(x.neg, r, x.exp.min(y.exp)),
                false,
                &mut work.words,
            )
        })
    }

    /// Like [`Self::round`], reusing the destination as in [`Self::add_into`].
    pub fn round_into<'a>(
        &mut self,
        out: &'a mut impl DecimalDestination,
        x: &Decimal,
    ) -> &'a Decimal {
        out.write(|work| {
            if !x.is_finite() {
                return self.round(x);
            }
            let q = work.copy(&x.coeff);
            self.finish_into(Decimal::raw(x.neg, q, x.exp), false, &mut work.words)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Context, Decimal, DecimalBuffer, Large};
    use crate::BigUint;

    fn address(x: &Decimal) -> Option<*const u64> {
        match &x.coeff {
            Large(a) => Some(a.as_ptr()),
            _ => None,
        }
    }

    #[test]
    fn exact_large_ratio_avoids_precision_sized_storage() {
        let x = Decimal::from(BigUint::from(10u8).pow(39));
        let mut ctx = Context::new(4096).unwrap_or_default();
        let mut buf = DecimalBuffer::default();
        assert_eq!(ctx.div_into(&mut buf, &x, &x), &Decimal::ONE);
        assert!(ctx.status().is_empty());
        assert_eq!(buf.work.words.capacity(), 0);
    }

    #[test]
    fn retain_across_rounding_and_inline_results() {
        let x = Decimal::from(BigUint::from(10u8).pow(99) + 7u8);
        let mut ctx = Context::new(100).unwrap_or_default();
        let mut buf = DecimalBuffer::default();
        let original = address(ctx.mul_into(&mut buf, &x, &x));
        assert!(original.is_some());
        assert_eq!(ctx.sub_into(&mut buf, &x, &x), &Decimal::ZERO);
        assert_eq!(buf.work.words.as_ptr(), original.unwrap_or_default());
        assert_eq!(address(ctx.add_into(&mut buf, &x, &x)), original);
        assert_eq!(
            address(ctx.div_into(&mut buf, &x, &Decimal::from(3))),
            original
        );
        let mut out = buf.into_inner();
        assert_eq!(address(ctx.round_into(&mut out, &x)), original);
    }
}
