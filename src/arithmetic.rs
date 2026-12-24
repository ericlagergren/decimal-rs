//! Basic arithmetic, quantization and adjacent representable values.

use core::cmp::Ordering;

use num_integer::Integer;

use crate::{
    BigUint, Context, Decimal, DecimalOperand, ExactDivisionError, MAX_PRECISION, Rounding, Small,
    Status, bounded::Value, coeff::fives as factors, interchange::Decoded,
};

/// Exponent gap below which aligning a dividend always beats reducing the
/// power of ten.
const RESIDUE: i64 = 512;

impl Decimal {
    /// Returns the exact finite quotient within the limits of [`Context::UNLIMITED`].
    ///
    /// The preferred exponent is the difference of the operand exponents.
    /// At the lower exponent bound, trailing zeros may be removed to
    /// represent the same value exactly.
    /// An exact zero keeps the quotient sign and may have its exponent clamped.
    /// Use [`Context::div`] when a rounded result is acceptable.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs first, then zero divisors (including 0/0).
    /// A repeating expansion and exhaustion of the precision or exponent
    /// range have distinct errors. No rounding fallback is performed.
    ///
    /// ```
    /// use decimal::{Decimal, ExactDivisionError};
    /// let one = Decimal::from(1);
    /// assert_eq!(one.checked_div_exact(&Decimal::from(8))?, Decimal::new(125, 3));
    /// assert_eq!(one.checked_div_exact(&Decimal::from(3)), Err(ExactDivisionError::NonTerminating));
    /// # Ok::<(), ExactDivisionError>(())
    /// ```
    pub fn checked_div_exact(&self, rhs: &Self) -> Result<Self, ExactDivisionError> {
        if !self.is_finite() || !rhs.is_finite() {
            return Err(ExactDivisionError::NonFinite);
        }
        if rhs.is_zero() {
            return Err(ExactDivisionError::DivisionByZero);
        }
        let mut ctx = Context::UNLIMITED;
        let (mut q, sticky) = ctx.finite_div(self, rhs)?;
        // A preferred exponent below Etiny can still represent an exact
        // result. Remove only the zeros needed to reach the lower bound.
        if q.exp < ctx.etiny() && !q.is_zero() {
            let cut =
                usize::try_from(ctx.etiny() - q.exp).map_err(|_| ExactDivisionError::Limit)?;
            if cut >= q.precision() || q.coeff.strip(cut) != cut {
                return Err(ExactDivisionError::Limit);
            }
            q.exp = ctx.etiny();
        }
        let q = ctx.finish(q, sticky);
        // Only a precision or exponent limit can turn a successfully
        // constructed exact coefficient into a nonfinite result in finish.
        if q.is_finite() {
            Ok(q)
        } else {
            Err(ExactDivisionError::Limit)
        }
    }
}

impl Context {
    /// Unary plus, with context rounding.
    pub fn plus(&mut self, x: &Decimal) -> Decimal {
        let mut z = self.round(x);
        if x.is_zero() && self.rounding != Rounding::Floor {
            z.neg = false;
        }
        z
    }

    /// Unary minus, with context rounding.
    pub fn minus(&mut self, x: &Decimal) -> Decimal {
        if x.is_nan() {
            return self.round(x);
        }
        self.plus(&-x)
    }

    /// Absolute value, with context rounding.
    pub fn abs(&mut self, x: &Decimal) -> Decimal {
        if x.is_nan() {
            self.round(x)
        } else {
            self.round(&x.abs())
        }
    }

    /// Adds `x` and `y`, rounding once to the context precision.
    ///
    /// The preferred exponent is the smaller operand exponent.
    /// Exact cancellation gives positive zero, except when rounding
    /// toward negative infinity.
    ///
    /// ```
    /// use decimal::{Context, Decimal};
    ///
    /// let mut ctx = Context::DEFAULT;
    /// let x: Decimal = "1.20".parse()?;
    /// let y: Decimal = "0.3".parse()?;
    /// assert_eq!(ctx.add(&x, &y).to_string(), "1.50");
    /// assert_eq!(ctx.add(&x, &-&x).to_string(), "0.00");
    /// # Ok::<(), decimal::ParseError>(())
    /// ```
    pub fn add(&mut self, x: &impl DecimalOperand, y: &impl DecimalOperand) -> Decimal {
        self.sum(&x.as_decimal(), &y.as_decimal(), false)
    }

    /// Subtracts the second operand.
    pub fn sub(&mut self, x: &impl DecimalOperand, y: &impl DecimalOperand) -> Decimal {
        self.sum(&x.as_decimal(), &y.as_decimal(), true)
    }

    /// Round an exact or sticky sum or product of compact operands without
    /// allocating. Keep 37 digits and a sticky bit, at least one digit more
    /// than the precision, so that the final rounding is the only one.
    fn compact(&mut self, v: Value) -> Option<Decimal> {
        const KEPT: i64 = 37;
        let cut = crate::bounded::digits(v.m) - KEPT;
        if self.p as i64 >= KEPT || self.exact || cut <= 0 {
            return None;
        }
        let (q, lost, _) = v.cut(cut);
        let coeff = Small(q.wrapping_to());
        Some(self.finish(Decimal::raw(v.neg, coeff, v.e + cut), lost))
    }

    /// Combine signs before alignment so subtraction never negates a NaN.
    fn sum(&mut self, x: &Decimal, y: &Decimal, subtract: bool) -> Decimal {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let ys = y.neg ^ subtract;
        if x.is_infinite() || y.is_infinite() {
            if x.is_infinite() && y.is_infinite() && x.neg != ys {
                return self.invalid();
            }
            return Decimal::INFINITY.with_sign(if x.is_infinite() { x.neg } else { ys });
        }

        // Equal scales need neither alignment nor an adjusted exponent.
        if x.exp == y.exp {
            let (negative, coeff) = if x.neg == ys {
                (x.neg, x.coeff.add(&y.coeff))
            } else {
                match x.coeff.cmp(&y.coeff) {
                    Ordering::Less => (ys, y.coeff.sub(&x.coeff)),
                    Ordering::Equal => (self.rounding == Rounding::Floor, Small(0)),
                    Ordering::Greater => (x.neg, x.coeff.sub(&y.coeff)),
                }
            };
            return self.finish(Decimal::raw(negative, coeff, x.exp), false);
        }
        // Keep a as the larger magnitude. On subtraction the
        // sign of a survives unless the operands cancel.
        let (a, b, sign) = if x.cmp_mag(y) == Ordering::Less {
            (y, x, ys)
        } else {
            (x, y, x.neg)
        };
        let opposite = x.neg != ys;
        let mut e = a.exp.min(b.exp);
        if a.is_zero() {
            return self.finish(
                Decimal::raw(
                    if opposite {
                        self.rounding == Rounding::Floor
                    } else {
                        sign
                    },
                    Small(0),
                    e,
                ),
                false,
            );
        }

        // Align in a bounded intermediate when an inline coefficient would
        // overflow.
        if let (Small(m), Small(n)) = (&a.coeff, &b.coeff)
            && *n != 0
            && self.p <= 36
            && a.adjusted() - e >= 37
        {
            let left = Decoded::finite(false, *m, a.exp).wide();
            let right = Decoded::finite(opposite, *n, b.exp).wide();
            let mut v = left.sum(right, false);
            v.neg = sign;
            if let Some(z) = self.compact(v) {
                return z;
            }
        }

        // Beyond the last significant digit plus two guard positions the
        // smaller operand only contributes its sign and whether it is zero.
        let guard = a.exp.min(a.adjusted() - self.p as i64 - 1) - 1;
        let right = if b.exp < guard && (b.is_zero() || b.adjusted() < guard) {
            if self.exact {
                return self.limit();
            }
            e = guard;
            Small(u128::from(!b.is_zero()))
        } else {
            b.coeff.scale((b.exp - e) as usize)
        };
        let left = a.coeff.scale((a.exp - e) as usize);
        let coeff = if opposite {
            left.sub(&right)
        } else {
            left.add(&right)
        };
        let neg = if opposite && coeff == Small(0) {
            self.rounding == Rounding::Floor
        } else {
            sign
        };
        self.finish(Decimal::raw(neg, coeff, e), false)
    }

    /// Compute the exact intermediate shared by multiplication and FMA.
    pub(crate) fn product(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        let neg = x.neg ^ y.neg;
        if x.is_infinite() || y.is_infinite() {
            if x.is_zero() || y.is_zero() {
                return self.invalid();
            }
            return Decimal::INFINITY.with_sign(neg);
        }
        Decimal::raw(neg, x.coeff.mul(&y.coeff), x.exp + y.exp)
    }

    /// Multiplies two values.
    pub fn mul(&mut self, x: &impl DecimalOperand, y: &impl DecimalOperand) -> Decimal {
        self.multiply(&x.as_decimal(), &y.as_decimal())
    }

    /// Round the exact product once, after handling NaN propagation.
    fn multiply(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        if let (Small(a), Small(b)) = (&x.coeff, &y.coeff)
            && self.p <= 36
            && x.is_finite()
            && y.is_finite()
            && a.checked_mul(*b).is_none()
        {
            let a = Decoded::finite(x.neg, *a, x.exp);
            let b = Decoded::finite(y.neg, *b, y.exp);
            if let Some(z) = self.compact(Value::product(a, b)) {
                return z;
            }
        }
        let p = self.product(x, y);
        self.finish(p, false)
    }

    /// Computes `x × y + z` with a single rounding.
    ///
    /// The exact product can exceed the precision or exponent limits
    /// while the sum still fits. An invalid product, such as infinity
    /// times zero, raises [`Status::INVALID_OPERATION`] before addition.
    ///
    /// ```
    /// use decimal::{Context, Decimal};
    ///
    /// let mut ctx = Context::new(3)?;
    /// let (x, y, z) = (Decimal::from(999), Decimal::from(2), Decimal::from(-1997));
    /// assert_eq!(ctx.fma(&x, &y, &z), Decimal::ONE);
    ///
    /// let rounded = ctx.mul(&x, &y);
    /// assert_eq!(ctx.add(&rounded, &z), Decimal::from(3));
    /// # Ok::<(), decimal::InvalidContext>(())
    /// ```
    pub fn fma(
        &mut self,
        x: &impl DecimalOperand,
        y: &impl DecimalOperand,
        z: &impl DecimalOperand,
    ) -> Decimal {
        self.fused(&x.as_decimal(), &y.as_decimal(), &z.as_decimal())
    }

    /// Compute `a * b + c * d` with a single final rounding.
    pub fn mul_add_mul(
        &mut self,
        a: &impl DecimalOperand,
        b: &impl DecimalOperand,
        c: &impl DecimalOperand,
        d: &impl DecimalOperand,
    ) -> Decimal {
        self.products(
            &a.as_decimal(),
            &b.as_decimal(),
            &c.as_decimal(),
            &d.as_decimal(),
            false,
        )
    }

    /// Compute `a * b - c * d` with a single final rounding.
    pub fn mul_sub_mul(
        &mut self,
        a: &impl DecimalOperand,
        b: &impl DecimalOperand,
        c: &impl DecimalOperand,
        d: &impl DecimalOperand,
    ) -> Decimal {
        self.products(
            &a.as_decimal(),
            &b.as_decimal(),
            &c.as_decimal(),
            &d.as_decimal(),
            true,
        )
    }

    /// An invalid product takes precedence over NaNs in the other pair.
    fn products(
        &mut self,
        a: &Decimal,
        b: &Decimal,
        c: &Decimal,
        d: &Decimal,
        sub: bool,
    ) -> Decimal {
        if [(a, b), (c, d)]
            .iter()
            .any(|(x, y)| (x.is_infinite() && y.is_zero()) || (x.is_zero() && y.is_infinite()))
        {
            return self.invalid();
        }
        if let Some(n) = self.nan(&[a, b, c, d]) {
            return n;
        }
        let x = self.product(a, b);
        let y = self.product(c, d);
        self.sum(&x, &y, sub)
    }

    /// Give invalid products priority over a NaN addend.
    fn fused(&mut self, x: &Decimal, y: &Decimal, z: &Decimal) -> Decimal {
        if (x.is_infinite() && y.is_zero()) || (x.is_zero() && y.is_infinite()) {
            return self.invalid();
        }
        if let Some(n) = self.nan(&[x, y, z]) {
            return n;
        }
        let p = self.product(x, y);
        self.add(&p, z)
    }

    /// Divides `x` by `y`, rounding once even for a subnormal result.
    ///
    /// An exact quotient retains trailing zeros up to the preferred
    /// exponent `x.exponent() - y.exponent()`. In [`Self::UNLIMITED`],
    /// a nonterminating quotient raises [`Status::INVALID_OPERATION`].
    ///
    /// A nonzero finite dividend divided by zero returns a signed
    /// infinity and raises [`Status::DIVISION_BY_ZERO`]. Zero divided
    /// by zero returns a quiet NaN and signals division undefined.
    pub fn div(&mut self, x: &impl DecimalOperand, y: &impl DecimalOperand) -> Decimal {
        self.divide(&x.as_decimal(), &y.as_decimal())
    }

    /// Select the exact or guarded quotient path after operand conversion.
    fn divide(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let neg = x.neg ^ y.neg;
        if x.is_infinite() && y.is_infinite() {
            return self.invalid();
        }
        if x.is_infinite() {
            return Decimal::INFINITY.with_sign(neg);
        }
        if y.is_infinite() {
            self.flags |= Status::CLAMPED;
            return Decimal::raw(neg, Small(0), self.etiny());
        }
        if y.is_zero() {
            if x.is_zero() {
                self.flags |= Status::DIVISION_UNDEFINED;
                return self.invalid();
            }
            self.flags |= Status::DIVISION_BY_ZERO;
            return Decimal::INFINITY.with_sign(neg);
        }
        match self.finite_div(x, y) {
            Ok((q, sticky)) => self.finish(q, sticky),
            Err(ExactDivisionError::Limit) => self.limit(),
            Err(_) => self.invalid(),
        }
    }

    /// Return the unrounded finite quotient and sticky bit. Preserve the reason
    /// exact coefficient construction failed until the caller can choose
    /// between a typed error and a context condition.
    fn finite_div(&self, x: &Decimal, y: &Decimal) -> Result<(Decimal, bool), ExactDivisionError> {
        let neg = x.neg ^ y.neg;
        let exp = x.exp - y.exp;
        if x.is_zero() {
            return Ok((Decimal::raw(neg, Small(0), exp), false));
        }
        if y.coeff == Small(1) {
            return Ok((Decimal::raw(neg, x.coeff.clone(), exp), false));
        }
        // Keep a guard digit. A successful bound also proves the sticky
        // bit, so it is safe to bypass the exact-quotient probe.
        let shift = self.p as i64 + 1 + y.precision() as i64 - x.precision() as i64;
        if !self.exact
            && let Some(q) = x.coeff.inexact_prefix(&y.coeff, shift, self.p + 2)
        {
            return Ok((Decimal::raw(neg, q, exp - shift), true));
        }
        if let Small(d) = y.coeff {
            if let Some((q, places)) = x.coeff.terminating(d) {
                return Ok((Decimal::raw(neg, q, exp - i64::from(places)), false));
            }
        } else if self.p >= 128 && x.coeff >= y.coeff {
            // Probe for an exact quotient before scaling.
            let (q, r) = x.coeff.div_rem(&y.coeff);
            if r == Small(0) {
                return Ok((Decimal::raw(neg, q, exp), false));
            }
        }
        if self.exact {
            // Split off the twos and fives of the divisor. The quotient
            // terminates in base ten iff the rest divides the dividend.
            // Shift by the full bit count, even on 32-bit targets.
            let mut b = y.coefficient();
            let mut twos = b.trailing_zeros().unwrap_or(0);
            b >>= twos;
            let mut fives = factors(&mut b, u64::MAX);
            let (mut a, r) = x.coefficient().div_rem(&b);
            if r != BigUint::ZERO {
                return Err(ExactDivisionError::NonTerminating);
            }
            let common = a.trailing_zeros().unwrap_or(0).min(twos);
            a >>= common;
            twos -= common;
            fives -= factors(&mut a, fives);
            let k = twos.max(fives);
            if k > MAX_PRECISION as u64 {
                return Err(ExactDivisionError::Limit);
            }
            a <<= k - twos;
            a *= num_traits::Pow::pow(BigUint::from(5u8), k - fives);
            return Ok((Decimal::raw(neg, a.into(), exp - k as i64), false));
        }

        // Exact division may shed only zeros introduced by scaling.
        let (mut q, r) = if shift >= 0 {
            x.coeff.scaled_div(&y.coeff, shift as usize)
        } else {
            x.coeff.div_rem(&y.coeff.scale((-shift) as usize))
        };
        let mut e = exp - shift;
        if r == Small(0) && shift > 0 {
            e += q.strip(shift as usize) as i64;
        }
        Ok((Decimal::raw(neg, q, e), r != Small(0)))
    }

    /// Truncating quotient with exponent zero.
    pub fn div_int(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        self.quot_rem(x, y, false, true).0
    }

    /// Remainder with the sign of the dividend.
    pub fn rem(&mut self, x: &impl DecimalOperand, y: &impl DecimalOperand) -> Decimal {
        self.remainder(&x.as_decimal(), &y.as_decimal(), false)
    }

    /// Remainder after division rounded to nearest integer, ties to even.
    pub fn rem_near(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        self.remainder(x, y, true)
    }

    /// Discard a quotient known to fit without ever constructing it.
    fn remainder(&mut self, x: &Decimal, y: &Decimal, near: bool) -> Decimal {
        // The quotient has at most two digits more than this difference,
        // even after rounding up.
        if x.exp.saturating_sub(y.exp) >= RESIDUE
            && x.is_finite()
            && y.is_finite()
            && x.adjusted() - y.adjusted() + 2 <= self.p as i64
            && let Some(x) = x.residue(y)
        {
            return self.quot_rem(&x, y, near, false).1;
        }
        self.quot_rem(x, y, near, false).1
    }

    /// Computes the truncating quotient and remainder together.
    pub fn div_rem(&mut self, x: &Decimal, y: &Decimal) -> (Decimal, Decimal) {
        // Report the union of the quotient and remainder conditions.
        if x.is_finite() && !x.is_zero() && y.is_zero() {
            self.raise(Status::DIVISION_BY_ZERO);
        }
        self.quot_rem(x, y, false, false)
    }

    /// Compute the integer quotient and optionally its signed remainder.
    pub(crate) fn quot_rem(
        &mut self,
        x: &Decimal,
        y: &Decimal,
        near: bool,
        only_q: bool,
    ) -> (Decimal, Decimal) {
        let both = |v: Decimal| (v.clone(), v);
        if let Some(n) = self.nan(&[x, y]) {
            return both(n);
        }
        let neg = x.neg ^ y.neg;
        if x.is_infinite() && y.is_infinite() {
            return both(self.invalid());
        }
        if x.is_zero() && y.is_zero() {
            self.flags |= Status::DIVISION_UNDEFINED;
            return both(self.invalid());
        }
        if x.is_infinite() || y.is_zero() {
            if only_q && y.is_zero() && x.is_finite() {
                self.flags |= Status::DIVISION_BY_ZERO;
            }
            return (
                Decimal::INFINITY.with_sign(neg),
                if only_q {
                    Decimal::ZERO
                } else {
                    self.invalid()
                },
            );
        }
        if y.is_infinite() {
            return (
                Decimal::ZERO.with_sign(neg),
                if only_q { Decimal::ZERO } else { self.round(x) },
            );
        }
        let delta = x.adjusted() - y.adjusted();
        if !x.is_zero() && delta > self.p as i64 {
            self.flags |= Status::DIVISION_IMPOSSIBLE;
            return both(self.invalid());
        }
        let e = x.exp.min(y.exp);
        if x.is_zero() || delta < -1 || (!near && delta < 0) {
            let r = if only_q {
                Decimal::ZERO
            } else if x.is_zero() {
                self.finish(Decimal::raw(x.neg, Small(0), e), false)
            } else {
                self.add(x, &Decimal::raw(x.neg, Small(0), e))
            };
            return (Decimal::ZERO.with_sign(neg), r);
        }
        if only_q
            && !near
            && let Some(q) = x
                .coeff
                .inexact_prefix(&y.coeff, x.exp - y.exp, delta as usize + 1)
        {
            if q.digits() > self.p {
                self.flags |= Status::DIVISION_IMPOSSIBLE;
                return both(self.invalid());
            }
            return (Decimal::raw(neg, q, 0), Decimal::ZERO);
        }
        // Only the operand with the larger exponent needs alignment.
        let scaled;
        let (a, b) = match x.exp.cmp(&y.exp) {
            Ordering::Equal => (&x.coeff, &y.coeff),
            Ordering::Less => {
                scaled = y.coeff.scale((y.exp - e) as usize);
                (&x.coeff, &scaled)
            }
            Ordering::Greater => {
                scaled = x.coeff.scale((x.exp - e) as usize);
                (&scaled, &y.coeff)
            }
        };
        let (mut q, mut r) = a.div_rem(b);
        let mut sign = x.neg;
        // Comparing r with b - r avoids doubling r. On a tie
        // choose the even quotient. Taking the next quotient
        // reverses the sign of the nonzero remainder.
        if near {
            let complement = b.sub(&r);
            let c = r.cmp(&complement);
            if c.is_gt() || (c.is_eq() && q.odd()) {
                q = q.add(&Small(1));
                r = complement;
                sign = !sign;
            }
        }
        if q.digits() > self.p {
            self.flags |= Status::DIVISION_IMPOSSIBLE;
            return both(self.invalid());
        }
        (
            Decimal::raw(neg, q, 0),
            if only_q {
                Decimal::ZERO
            } else {
                self.finish(Decimal::raw(sign, r, e), false)
            },
        )
    }

    /// Rounds `x` to the requested number of fractional places.
    ///
    /// Negative scales round to tens, hundreds, and so on. If the
    /// requested exponent or the rounded coefficient cannot fit,
    /// the result is NaN and [`Status::INVALID_OPERATION`] is raised.
    ///
    /// ```
    /// use decimal::{Context, Decimal, Rounding};
    ///
    /// let mut ctx = Context::DEFAULT.with_rounding(Rounding::HalfEven);
    /// let x = Decimal::new(1245, 3);
    /// assert_eq!(ctx.quantize(&x, 2).to_string(), "1.24");
    /// assert_eq!(ctx.quantize(&Decimal::from(125), -1), Decimal::from(120));
    /// ```
    pub fn quantize(&mut self, x: &Decimal, scale: i64) -> Decimal {
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        let Some(e) = scale.checked_neg() else {
            return self.invalid();
        };
        if !x.is_finite() || e < self.etiny() || e > self.emax {
            return self.invalid();
        }
        if x.is_zero() {
            return self.finish(Decimal::raw(x.neg, Small(0), e), false);
        }
        if x.adjusted() - e >= self.p as i64 {
            return self.invalid();
        }
        let (mut q, inexact, half) = if x.exp >= e {
            (x.coeff.scale((x.exp - e) as usize), false, Ordering::Less)
        } else {
            x.coeff.discard(e - x.exp, false)
        };
        if inexact && self.rounding.increment(x.neg, q.last(), half) {
            q = q.add(&Small(1));
        }
        let z = Decimal::raw(x.neg, q, e);
        if z.precision() > self.p || z.adjusted() > self.emax {
            return self.invalid();
        }
        if e > x.exp {
            self.flags |= Status::ROUNDED;
        }
        if inexact {
            self.flags |= Status::INEXACT;
        }
        self.finish(z, false)
    }

    /// Rounds to the quantum of a second value.
    pub fn quantize_like(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        if y.is_infinite() {
            if x.is_infinite() {
                return x.clone();
            }
            return self.invalid();
        }
        self.quantize(x, y.scale())
    }

    /// Rounds to integral value independently of precision and exponent bounds.
    pub fn round_to_int(&mut self, x: &Decimal) -> Decimal {
        self.integral(x, self.rounding, true)
    }

    /// Rounds to an integer without raising Inexact or Rounded.
    pub fn integral_value(&mut self, x: &Decimal) -> Decimal {
        self.integral(x, self.rounding, false)
    }

    /// Greatest integer no larger than the operand.
    pub fn floor(&mut self, x: &Decimal) -> Decimal {
        self.integral(x, Rounding::Floor, false)
    }

    /// Least integer no smaller than the operand.
    pub fn ceil(&mut self, x: &Decimal) -> Decimal {
        self.integral(x, Rounding::Ceiling, false)
    }

    /// Round to exponent zero and optionally report discarded digits.
    fn integral(&mut self, x: &Decimal, r: Rounding, signal: bool) -> Decimal {
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.exp >= 0 {
            return x.clone();
        }
        let (mut q, lost, half) = x.coeff.discard(-x.exp, false);
        if lost && r.increment(x.neg, q.last(), half) {
            q = q.add(&Small(1));
        }
        if signal && !x.is_zero() {
            self.flags |= Status::ROUNDED;
            if lost {
                self.flags |= Status::INEXACT;
            }
        }
        Decimal::raw(x.neg, q, 0)
    }

    /// Rounds, then removes insignificant trailing zeros.
    pub fn reduce(&mut self, x: &Decimal) -> Decimal {
        let mut z = self.round(x);
        if z.is_zero() {
            z.exp = 0;
        } else if z.is_finite() {
            // An exponent gap can exceed usize on 32-bit targets.
            let limit = usize::try_from(self.etop() - z.exp).unwrap_or(usize::MAX);
            z.exp += z.coeff.strip(limit) as i64;
        }
        z
    }

    /// Next representable number toward positive infinity.
    pub fn next_plus(&mut self, x: &Decimal) -> Decimal {
        self.next(x, false)
    }

    /// Next representable number toward negative infinity.
    pub fn next_minus(&mut self, x: &Decimal) -> Decimal {
        self.next(x, true)
    }

    /// Step in the direction selected by the sign of a tiny perturbation.
    fn next(&mut self, x: &Decimal, neg: bool) -> Decimal {
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_infinite() {
            return if x.neg == neg {
                x.clone()
            } else {
                self.max_finite(x.neg)
            };
        }
        let mut c = self.with_rounding(if neg {
            Rounding::Floor
        } else {
            Rounding::Ceiling
        });
        let z = c.round(x);
        if z != *x {
            return z;
        }
        let step = Decimal::raw(neg, Small(1), self.etiny() - 1);
        c.add(&z, &step)
    }

    /// Advances one representable value toward a target.
    pub fn next_toward(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        if x == y {
            return x.copy_sign(y);
        }
        let z = self.next(x, x > y);
        if z.is_infinite() {
            self.flags |= Status::OVERFLOW | Status::INEXACT | Status::ROUNDED;
        } else if z.is_zero() || z.adjusted() < self.emin {
            self.flags |= Status::UNDERFLOW | Status::SUBNORMAL | Status::INEXACT | Status::ROUNDED;
            if z.is_zero() {
                self.flags |= Status::CLAMPED;
            }
        }
        z
    }
}

impl Decimal {
    /// Replace a dividend of much larger scale by its residue modulo twice
    /// the divisor. This keeps the remainder and the parity of the quotient.
    /// Return `None` where aligning the operands directly is cheaper.
    pub(crate) fn residue(&self, b: &Self) -> Option<Self> {
        let shift = self.exp.saturating_sub(b.exp);
        // Each squaring reduces a product of two residues by long division.
        if shift < RESIDUE || self.is_zero() || b.is_zero() || shift / 64 < b.precision() as i64 + 8
        {
            return None;
        }
        let modulus = b.coefficient() << 1usize;
        let factor = BigUint::from(10u8).modpow(&shift.unsigned_abs().into(), &modulus);
        let m = (self.coefficient() % &modulus) * factor % modulus;
        Some(Self::raw(self.neg, m.into(), b.exp))
    }

    /// Removes trailing fractional zeros, or all trailing zeros for a positive exponent.
    pub fn trim(&self) -> Decimal {
        let mut z = self.clone();
        if z.is_zero() {
            z.exp = 0;
        } else if z.is_finite() {
            let limit = if z.exp > 0 {
                z.precision()
            } else {
                usize::try_from(-z.exp).unwrap_or(usize::MAX)
            };
            z.exp += z.coeff.strip(limit) as i64;
        }
        z
    }
}

impl Context {
    /// Quantizes using the numerical value of the second operand as the exponent.
    pub fn rescale(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        if x.is_infinite() && y.is_infinite() {
            return x.clone();
        }
        match i64::try_from(y).ok().and_then(i64::checked_neg) {
            Some(scale) => self.quantize(x, scale),
            None => self.invalid(),
        }
    }
}
