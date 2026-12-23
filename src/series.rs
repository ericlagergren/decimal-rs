//! Continued fractions and binary splitting.

use core::ops::Range;

use crate::{Context, Decimal, MAX_PRECISION, Small, Status};

/// Generalized continued fraction term. The first term supplies only b₀.
#[derive(Clone, Debug)]
pub struct Term {
    /// Partial numerator.
    pub a: Decimal,
    /// Partial denominator.
    pub b: Decimal,
}

/// Factors for a series with term (aₙ / bₙ) ∏ᵢ₌₀ⁿ (pᵢ / qᵢ).
#[derive(Clone, Debug)]
pub struct Factors {
    /// Numerator of the term.
    pub a: Decimal,
    /// Denominator of the term.
    pub b: Decimal,
    /// Numerator of the cumulative product.
    pub p: Decimal,
    /// Denominator of the cumulative product.
    pub q: Decimal,
}

/// For an interval [lo, hi), b, p and q are the products
/// of the corresponding factors. The partial sum is t/(b*q).
/// Merging adjacent intervals scales the right-hand sum by
/// p_left/q_left. Keeping t integral defers division until
/// the root, so no intermediate quotient needs rounding.
#[derive(Debug)]
struct Split {
    /// Product of term denominators.
    b: Decimal,
    /// Product of cumulative numerators.
    p: Decimal,
    /// Product of cumulative denominators.
    q: Decimal,
    /// Combined numerator over the product of b and q.
    t: Decimal,
}

impl Split {
    /// Join adjacent intervals in order, preserving the cumulative product.
    fn merge(self, right: Self, c: &mut Context) -> Self {
        let lp = c.mul(&self.b, &self.p);
        let rq = c.mul(&right.b, &right.q);
        let left = c.mul(&rq, &self.t);
        let t = c.fma(&lp, &right.t, &left);
        Self {
            b: c.mul(&self.b, &right.b),
            p: c.mul(&self.p, &right.p),
            q: c.mul(&self.q, &right.q),
            t,
        }
    }

    /// Recursively split a nonempty half-open interval.
    fn compute(c: &mut Context, r: Range<u64>, f: &mut impl FnMut(u64) -> Factors) -> Self {
        let n = r.end - r.start;
        if n == 1 {
            let Factors { a, b, p, q } = f(r.start);
            let t = c.mul(&a, &p);
            Self { b, p, q, t }
        } else {
            let mid = r.start + n / 2;
            let left = Self::compute(c, r.start..mid, f);
            let right = Self::compute(c, mid..r.end, f);
            left.merge(right, c)
        }
    }

    /// Perform the deferred division in the caller's context.
    fn eval(&self, c: &mut Context) -> Decimal {
        let mut exact = Context::UNLIMITED;
        let d = exact.mul(&self.b, &self.q);
        c.raise(exact.status());
        c.div(&self.t, &d)
    }
}

impl Context {
    /// Add guard digits for convergence checks within the precision ceiling.
    fn guard(&self) -> Self {
        if self.exact {
            return Self::UNLIMITED;
        }
        Self {
            p: (self.p + 12).min(MAX_PRECISION),
            ..Self::DEFAULT
        }
    }

    /// Discard intermediate rounding flags and round the final approximation.
    fn series_result(&mut self, c: &Self, x: &Decimal) -> Decimal {
        self.flags |= c.flags & !(Status::ROUNDED | Status::INEXACT | Status::SUBNORMAL);
        self.round(x)
    }

    /// Evaluates a generalized continued fraction using the
    /// Wallis recurrence.
    ///
    /// The first term supplies only its denominator. An empty
    /// iterator returns `None`. Evaluation stops when consecutive
    /// approximants agree at the working precision or a result
    /// is nonfinite. Agreement is a convergence heuristic.
    /// Bound the iterator if the sequence might diverge.
    ///
    /// ```
    /// use decimal::{Context, Decimal, Term};
    ///
    /// let mut ctx = Context::new(8)?;
    /// let ones = core::iter::repeat_n(Term { a: Decimal::ONE, b: Decimal::ONE }, 80);
    /// assert_eq!(ctx.wallis(ones).unwrap().to_string(), "1.6180340");
    /// # Ok::<(), decimal::InvalidContext>(())
    /// ```
    pub fn wallis(&mut self, terms: impl IntoIterator<Item = Term>) -> Option<Decimal> {
        let mut iter = terms.into_iter();
        let mut c = self.guard();
        let (mut a, mut a0, mut b, mut b0) =
            (iter.next()?.b, Decimal::ONE, Decimal::ONE, Decimal::ZERO);
        let mut value = a.clone();
        for t in iter {
            let u = c.mul(&a0, &t.a);
            let v = c.mul(&b0, &t.a);
            let aa = c.fma(&a, &t.b, &u);
            let bb = c.fma(&b, &t.b, &v);
            (a, a0, b, b0) = (aa, a, bb, b);
            if b.is_zero() {
                continue;
            }
            let next = c.div(&a, &b);
            let done = next == value || !next.is_finite();
            value = next;
            if done {
                break;
            }
        }
        if b.is_zero() {
            value = c.div(&a, &b);
        }
        Some(self.series_result(&c, &value))
    }

    /// Modified Lentz evaluation. The first partial numerator is ignored.
    /// Use an iterator limit when convergence is unknown.
    pub fn lentz(&mut self, terms: impl IntoIterator<Item = Term>) -> Option<Decimal> {
        let mut it = terms.into_iter().peekable();
        let first = it.next()?.b;
        if it.peek().is_none() {
            return Some(self.round(&first));
        }
        let mut c = self.guard();
        let p = c.p;
        let safe = |v: Decimal| {
            if v.is_zero() {
                Decimal::raw(false, Small(1), -2 * (p as i64))
            } else {
                v
            }
        };
        let mut f = safe(first);
        let mut a = f.clone();
        let mut b = Decimal::ZERO;
        for t in it {
            let v = safe(c.fma(&t.a, &b, &t.b));
            b = c.div(&Decimal::ONE, &v);
            let v = c.div(&t.a, &a);
            a = safe(c.add(&t.b, &v));
            let ratio = c.mul(&a, &b);
            let next = c.mul(&f, &ratio);
            let done = f == next
                || !next.is_finite()
                || c.sub(&ratio, &Decimal::ONE).abs()
                    < Decimal::raw(false, Small(1), -(self.p as i64) - 6);
            f = next;
            if done {
                break;
            }
        }
        Some(self.series_result(&c, &f))
    }

    /// Evaluates a factored series over a half-open range by
    /// balanced binary splitting.
    ///
    /// The product in [`Factors`] starts at the first index of
    /// the range. An empty range returns zero. Products and sums
    /// use [`Self::UNLIMITED`], followed by one division in the
    /// caller's context.
    ///
    /// ```
    /// use decimal::{Context, Decimal, Factors};
    ///
    /// let mut ctx = Context::DEFAULT;
    /// let sum = ctx.binary_split(1..5, |i| Factors {
    ///     a: Decimal::from(i),
    ///     b: Decimal::ONE,
    ///     p: Decimal::ONE,
    ///     q: Decimal::ONE,
    /// });
    /// assert_eq!(sum, Decimal::from(10));
    /// ```
    pub fn binary_split(
        &mut self,
        range: Range<u64>,
        mut terms: impl FnMut(u64) -> Factors,
    ) -> Decimal {
        if range.is_empty() {
            return Decimal::ZERO;
        }
        let mut c = Self::UNLIMITED;
        let state = Split::compute(&mut c, range, &mut terms);
        self.flags |= c.flags;
        state.eval(self)
    }

    /// Doubles the prefix until two successive guarded sums agree or the limit is reached.
    /// Returns None if convergence was not detected. Terms are generated once.
    pub fn binary_split_dynamic(
        &mut self,
        limit: u64,
        mut terms: impl FnMut(u64) -> Factors,
    ) -> Option<Decimal> {
        if limit < 2 {
            return None;
        }
        let mut c = Self::UNLIMITED;
        let mut work = self.guard();
        let mut state = Split::compute(&mut c, 0..1, &mut terms);
        let mut old = state.eval(&mut work);
        let mut n = 1u64;
        while n < limit {
            let end = n.saturating_mul(2).min(limit);
            state = state.merge(Split::compute(&mut c, n..end, &mut terms), &mut c);
            let value = state.eval(&mut work);
            if value == old || !value.is_finite() {
                self.flags |= c.flags;
                return Some(self.series_result(&work, &value));
            }
            old = value;
            n = end;
        }
        None
    }
}
