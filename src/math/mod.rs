//! Context-controlled roots, norms and transcendental functions.
//!
//! A method accepts decimal operands and records conditions on the caller's
//! context. Some operations fix their own rounding rule. In particular, sqrt
//! uses nearest even and sqrt_round accepts a direction. The binary working
//! precision and argument reduction budgets are separate from the result's
//! decimal precision.

use self::work::Work;
use crate::{
    BigUint, Coeff, Context, Decimal, DecimalOperand, MAX_EXPONENT, Rounding, Small, Status,
    elementary::approx::{Arg, Exp, Log, Op, Rounded, angle},
};

mod extended;
mod gamma;
mod gaussian;
mod long;
mod phase;
mod trig;
pub(crate) mod window;
mod work;
pub(crate) use trig::Reduced;

impl Context {
    /// Computes the square root, rounded to nearest with ties
    /// to even, independently of [`Context::rounding`].
    ///
    /// The preferred exponent is half the operand exponent,
    /// rounded down. A negative nonzero operand signals
    /// [`Status::INVALID_OPERATION`]. Signed zero keeps its sign.
    ///
    /// ```
    /// use numkit::{Context, Decimal, Rounding};
    ///
    /// let mut ctx = Context::new(3)?.with_rounding(Rounding::Ceiling);
    /// assert_eq!(ctx.sqrt(&Decimal::from(2)), Decimal::new(141, 2));
    /// assert_eq!(ctx.sqrt(&Decimal::new(400, 2)).to_string(), "2.0");
    /// # Ok::<(), numkit::InvalidContext>(())
    /// ```
    pub fn sqrt(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.sqrt_with(&x.as_decimal(), Rounding::HalfEven)
    }

    /// Round the integer-root approximation in the requested direction.
    fn sqrt_with(&mut self, x: &Decimal, rounding: Rounding) -> Decimal {
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_zero() {
            return self.finish(Decimal::raw(x.neg, Small(0), x.exp.div_euclid(2)), false);
        }
        if x.neg {
            return self.invalid();
        }
        if x.is_infinite() {
            return x.clone();
        }
        if let Some(z) = self.root_limbs(x, rounding) {
            return z;
        }
        // Make the exponent even. Euclidean division is
        // important for negative odd exponents. For example,
        // sqrt(9 × 10^-3) = sqrt(90) × 10^-2.
        let mut m = x.coeff.scale(x.exp.rem_euclid(2) as usize);
        let mut e = x.exp.div_euclid(2);
        // A root boundary with p+1 digits has a square of at most 2p+2.
        // Digits below that only show that the root is inexact.
        let mut tail = false;
        if !self.exact
            && let Some((head, cut, lost)) = m.leading(2 * self.p + 6, 2)
        {
            (m, tail) = (head, lost);
            e += (cut / 2) as i64;
        }
        let initial = m.digits().div_ceil(2);
        let shift = if self.exact {
            0
        } else {
            (self.p + 1).saturating_sub(initial)
        };
        m = m.scale(shift * 2);
        let (mut root, square) = m.sqrt();
        // The integer root supplies one guard digit. If its
        // square differs from m, the discarded tail is nonzero
        // and a guard digit of 5 cannot be an exact midpoint.
        let sticky = tail || !square;
        if self.exact && sticky {
            return self.invalid();
        }
        e -= shift as i64;
        if !sticky {
            e += root.strip(shift) as i64;
        }
        let mode = self.rounding;
        self.rounding = rounding;
        let old = self.flags;
        let z = self.finish(Decimal::raw(false, root, e), sticky);
        if !sticky && !z.is_nan() && z.coeff.square() == m {
            self.flags = (self.flags & !Status::ROUNDED) | old;
        }
        self.rounding = mode;
        z
    }
}

/// Largest workspace, in decimal places including guard digits.
const MATH_PLACES: usize = 100_000;

impl Context {
    /// Validate restricted context and operand bounds before allocating a
    /// workspace.
    fn check_math(&mut self, args: &[&Decimal]) -> bool {
        if !self.restricted {
            return true;
        }
        if self.p > 999999 || self.emin < -999999 || self.emax > 999999 {
            self.flags |= Status::INVALID_CONTEXT | Status::INVALID_OPERATION;
            return false;
        }
        if args
            .iter()
            .any(|x| x.is_finite() && !x.is_zero() && !(-1999997..=999999).contains(&x.adjusted()))
        {
            self.flags |= Status::INVALID_OPERATION;
            return false;
        }
        true
    }

    /// Budget for precision, cancellation, argument reduction and guard
    /// digits.
    fn math_work(&mut self, extra: usize) -> Option<Work> {
        // The extra places compensate for cancellation and
        // argument reduction. The 32 guard places are a working
        // margin, not an error bound for the final digit.
        let places = self.p.saturating_add(extra).saturating_add(32);
        if places > MATH_PLACES || self.exact {
            self.flags |= Status::INSUFFICIENT_STORAGE;
            None
        } else {
            Some(Work::new(places))
        }
    }

    /// Evaluate with a word kernel for up to 70 digits. None means that the
    /// operands, the range or the rounding need the general path. `nearest`
    /// selects ties to even instead of the context rounding.
    fn quick(&mut self, op: Option<Op>, nearest: bool) -> Option<Decimal> {
        if self.exact {
            return None;
        }
        let mode = if nearest {
            Rounding::HalfEven
        } else {
            self.rounding
        };
        let op = op?;
        let z = self.accept(match self.p {
            ..=16 => op.eval::<2>()?.round(self.p, mode)?,
            17..=34 => op.eval::<3>()?.round(self.p, mode)?,
            35..=70 => op.eval::<5>()?.round(self.p, mode)?,
            _ => return None,
        })?;
        self.flags |= Status::INEXACT | Status::ROUNDED;
        Some(z)
    }

    /// Like [`Self::quick`] for the sine and cosine after one reduction.
    fn quick_pair(&mut self, x: Arg) -> Option<(Decimal, Decimal)> {
        let (sin, cos) = match self.p {
            ..=16 => angle::<2>(x, self.p, self.rounding)?,
            17..=34 => angle::<3>(x, self.p, self.rounding)?,
            35..=70 => angle::<5>(x, self.p, self.rounding)?,
            _ => return None,
        };
        let pair = (self.accept(sin)?, self.accept(cos)?);
        self.flags |= Status::INEXACT | Status::ROUNDED;
        Some(pair)
    }

    /// Accept an inexact result of a word kernel inside the normal range.
    fn accept(&self, (neg, c, exp): Rounded) -> Option<Decimal> {
        // Tininess is decided before rounding, and a value below the least
        // normal number can round up to it.
        let adjusted = exp + self.p as i64 - 1;
        if adjusted <= self.emin || adjusted > self.emax || exp > self.etop() {
            return None;
        }
        let [a, b, x, y] = c;
        let coeff = if x | y == 0 {
            Small(u128::from(b) << 64 | u128::from(a))
        } else {
            let mut n = BigUint::from(u128::from(y) << 64 | u128::from(x));
            n <<= 128;
            Coeff::from(n + (u128::from(b) << 64 | u128::from(a)))
        };
        Some(Decimal::raw(neg, coeff, exp))
    }

    /// Digits lost when a function vanishes at one. The first nonlinear
    /// term is another factor of the difference below the leading one.
    /// Never request more than the full input precision.
    fn near_one(x: &Decimal) -> usize {
        if !(-1..=0).contains(&x.adjusted()) {
            return 0;
        }
        let mut exact = Self::UNLIMITED;
        let gap = exact.sub(&x.abs(), &Decimal::ONE);
        if !gap.is_finite() || gap.is_zero() {
            return x.precision();
        }
        let lost = usize::try_from(-gap.adjusted()).unwrap_or(0);
        (2 * lost).min(x.precision())
    }

    /// Whether the guard digits decide the rounding of an approximation.
    ///
    /// Working errors stay far below 10^12 units of the last place. Digits
    /// within that distance of a representable value or a midpoint leave
    /// the direction open.
    fn certain(&self, v: &Decimal) -> bool {
        self.decided(v, false)
    }

    /// The same test. A result rounded to nearest depends only on its
    /// distance from a midpoint.
    fn decided(&self, v: &Decimal, nearest: bool) -> bool {
        if !v.is_finite() || v.is_zero() {
            return true;
        }
        let digits = v.precision() as i64;
        let cut = (digits - self.p as i64).max(self.etiny() - v.exp);
        if !(14..=digits).contains(&cut) {
            return true;
        }
        let r = v.coeff.low(cut as usize);
        let error = Small(1_000_000_000_000);
        let half = Small(5).scale(cut as usize - 1);
        let gap = if r < half { half.sub(&r) } else { r.sub(&half) };
        gap > error && (nearest || (r > error && Small(1).scale(cut as usize).sub(&r) > error))
    }

    /// Take a second, much longer approximation as exact if it still lies on
    /// a representable value or a midpoint, as for 4^1.5 or log 3 to base 9.
    /// Otherwise its truncation error would select the direction.
    fn settle(&self, v: Decimal) -> Decimal {
        if self.certain(&v) {
            return v;
        }
        // The error bound in `certain` covers at most 13 digits.
        let mut nearest = Self {
            p: v.precision().saturating_sub(13).max(1),
            ..Self::DEFAULT
        };
        nearest.round(&v)
    }

    /// Evaluate with `extra` places. If the rounding is not certain, repeat
    /// with enough places for the digits of the operands.
    ///
    /// The functions rounded to nearest are irrational after their exact
    /// cases, so more places eventually separate them from a midpoint. At
    /// the workspace limit the last approximation is used, which is within
    /// one unit in the last place. Other functions can be exact here.
    fn refined(
        &mut self,
        extra: usize,
        args: &[&Decimal],
        nearest: bool,
        f: impl Fn(&Work) -> Option<Decimal>,
    ) -> Decimal {
        let Some(w) = self.math_work(extra) else {
            return Decimal::NAN;
        };
        let Some(mut v) = f(&w) else {
            return self.limit();
        };
        let mut more = extra;
        while !self.decided(&v, nearest) {
            let next = self.retry(more, args);
            if next == more {
                break;
            }
            more = next;
            v = f(&Work::new(self.p + more + 32)).unwrap_or(v);
            if !nearest {
                v = self.settle(v);
                break;
            }
        }
        self.approximate(v, nearest)
    }

    /// Extra places for a second evaluation within the workspace limit.
    fn retry(&self, extra: usize, args: &[&Decimal]) -> usize {
        let mut more = 2 * (extra + self.p) + 64;
        for x in args {
            if x.is_finite() {
                let zeros = usize::try_from(-x.adjusted()).unwrap_or(0);
                more = more
                    .saturating_add(x.precision())
                    .saturating_add(zeros.saturating_mul(3));
            }
        }
        more.min(MATH_PLACES.saturating_sub(self.p + 32)).max(extra)
    }

    /// Round an inexact approximation, restoring the caller's rounding mode.
    fn approximate(&mut self, x: Decimal, nearest: bool) -> Decimal {
        let old = self.rounding;
        if nearest {
            self.rounding = Rounding::HalfEven;
        }
        self.flags |= Status::INEXACT | Status::ROUNDED;
        if !x.is_zero() && x.adjusted() < self.emin {
            self.flags |= Status::UNDERFLOW;
        }
        let z = self.finish(x, false);
        self.rounding = old;
        z
    }

    /// Produce an out-of-range result without expanding a huge power of ten.
    fn extreme(&mut self, neg: bool, large: bool) -> Decimal {
        if large {
            self.overflow(neg)
        } else {
            self.finish(Decimal::raw(neg, Small(1), self.etiny() - 2), false)
        }
    }

    /// Natural exponential, rounded to nearest with even ties.
    pub fn exp(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.exponential(&x.as_decimal())
    }

    /// Handle exact and out-of-range cases before constructing the workspace.
    fn exponential(&mut self, x: &Decimal) -> Decimal {
        if !self.check_math(&[x]) {
            return Decimal::NAN;
        }
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_infinite() {
            return if x.neg {
                Decimal::ZERO
            } else {
                Decimal::INFINITY
            };
        }
        if x.is_zero() {
            return Decimal::ONE;
        }
        if x.adjusted() > 18 {
            let r = self.rounding;
            self.rounding = Rounding::HalfEven;
            let z = self.extreme(false, !x.neg);
            self.rounding = r;
            return z;
        }
        if let Some(z) = self.quick(Arg::new(x).map(|x| Op::Exp(Exp::Natural, x)), true) {
            return z;
        }
        self.refined(0, &[x], true, |w| Some(w.exp(&w.fixed(x))))
    }

    /// Euler's number.
    pub fn e(&mut self) -> Decimal {
        self.exp(&Decimal::ONE)
    }

    /// Returns the natural logarithm, rounded to nearest with
    /// ties to even.
    ///
    /// Both signs of zero yield negative infinity. A negative
    /// nonzero operand signals [`Status::INVALID_OPERATION`].
    /// The result for one is exactly zero.
    pub fn ln(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.logarithm(&x.as_decimal(), false)
    }

    /// Logarithm to base ten, exact for powers of ten when representable.
    pub fn log10(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.logarithm(&x.as_decimal(), true)
    }

    /// Handle logarithm domains and exact powers before series evaluation.
    fn logarithm(&mut self, x: &Decimal, base10: bool) -> Decimal {
        if !self.check_math(&[x]) {
            return Decimal::NAN;
        }
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_zero() {
            return -Decimal::INFINITY;
        }
        if x.neg {
            return self.invalid();
        }
        if x.is_infinite() {
            return Decimal::INFINITY;
        }
        if *x == Decimal::ONE {
            return Decimal::ZERO;
        }
        if base10 {
            let mut m = x.coeff.clone();
            m.strip(x.precision());
            if m == Small(1) {
                // Unlike other exact operations, ignore the context rounding
                // when the integer needs more digits than the precision.
                let mut c = self.with_rounding(Rounding::HalfEven);
                let z = c.round(&Decimal::from(x.adjusted()));
                self.flags = c.flags;
                return z;
            }
        }

        let op = if base10 { Log::Decimal } else { Log::Natural };
        if let Some(z) = self.quick(Arg::new(x).map(|x| Op::Log(op, x)), true) {
            return z;
        }

        if let Some(z) = self.long_logarithm(x, base10) {
            return z;
        }

        // Extra places retain cancellation in ln(1 + epsilon).
        self.refined(Self::near_one(x), &[x], true, |w| {
            let mut v = w.ln(x);
            if base10 {
                v = w.div(&v, &w.ln10());
            }
            Some(w.decimal(&v))
        })
    }

    /// Raises `x` to the power `y`.
    ///
    /// Integer powers use exact products while the intermediate
    /// size is practical. A power of one half uses the square-root
    /// kernel with the context rounding mode. Other powers may
    /// require the logarithm and exponential approximations.
    ///
    /// Zero to the power zero and a negative finite nonzero base
    /// with a fractional exponent signal [`Status::INVALID_OPERATION`].
    pub fn pow(&mut self, x: &impl DecimalOperand, y: &impl DecimalOperand) -> Decimal {
        self.power(&x.as_decimal(), &y.as_decimal())
    }

    /// Separate integer powers and square roots from logarithmic evaluation.
    fn power(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        if y.is_zero() {
            return if x.is_zero() {
                self.invalid()
            } else {
                Decimal::ONE
            };
        }
        let integral = y.is_integer();
        // decNumber's decGetInt reserves different sentinels at either end.
        // Powers outside its integer path use the restricted math checks.
        if self.restricted
            && !(integral
                && i64::try_from(y).is_ok_and(|n| (-1_999_999_997..=999_999_999).contains(&n)))
            && !self.check_math(&[x, y])
        {
            return Decimal::NAN;
        }
        if x.neg && !x.is_zero() && !integral {
            return self.invalid();
        }
        let neg = x.neg && integral && y.exp <= 0 && y.coeff.discard(-y.exp, false).0.odd();
        if x.is_zero() || x.is_infinite() {
            return if x.is_zero() == y.neg {
                Decimal::INFINITY
            } else {
                Decimal::ZERO
            }
            .with_sign(neg);
        }
        let mag = x.abs();
        if y.is_infinite() && mag != Decimal::ONE {
            return if (mag > Decimal::ONE) ^ y.neg {
                Decimal::INFINITY
            } else {
                Decimal::ZERO
            };
        }
        if integral {
            if let Ok(n) = i64::try_from(y) {
                if n == 1 {
                    return self.round(x);
                }
                if n == -1 {
                    return self.div(&Decimal::ONE, x);
                }

                // Keep integer powers exact when their size is comparable to
                // the requested precision. Avoid building unbounded products
                // for small-precision requests with enormous integer exponents.
                let work_limit = (self.p as u64 * 4).clamp(50_000, crate::MAX_PRECISION as u64);
                if n.unsigned_abs() <= work_limit / x.precision() as u64 {
                    let exponent = (i128::from(x.exp) * i128::from(n.unsigned_abs()))
                        .clamp(-2 * i128::from(MAX_EXPONENT), 2 * i128::from(MAX_EXPONENT))
                        as i64;
                    let v = Decimal::raw(neg, x.coeff.pow(n.unsigned_abs() as usize), exponent);
                    return if n < 0 {
                        self.div(&Decimal::ONE, &v)
                    } else {
                        self.finish(v, false)
                    };
                }
            }

            // Exact powers of ten, including large exponents. Preserve trailing
            // zeros up to the precision limit without materializing a giant integer.
            let mut m = x.coeff.clone();
            let zeros = m.strip(x.precision());
            if m == Small(1) {
                let e = x.adjusted();
                let n = i64::try_from(y).unwrap_or(if y.neg { i64::MIN } else { i64::MAX });
                let adj = (i128::from(e) * i128::from(n))
                    .clamp(-2 * i128::from(MAX_EXPONENT), 2 * i128::from(MAX_EXPONENT))
                    as i64;
                let places = if n > 0 {
                    zeros
                        .saturating_mul(usize::try_from(n).unwrap_or(usize::MAX))
                        .min(self.p)
                } else {
                    0
                };
                return self.finish(
                    Decimal::raw(neg, Small(1).scale(places), adj - places as i64),
                    false,
                );
            }
        }
        if self.exact {
            return self.invalid();
        }
        if mag == Decimal::ONE {
            return self.approximate(
                Decimal::raw(false, Small(1).scale(self.p - 1), 1 - self.p as i64),
                false,
            );
        }
        if *y == Decimal::new(5, 1) {
            let mut c = *self;
            c.flags = Status::EMPTY;
            // Padding to the full power precision already places the result
            // below Etop. Do not signal a clamp on the intermediate root.
            c.clamp = false;
            let mut z = c.sqrt_with(x, self.rounding);
            if z.is_finite() && !z.is_zero() {
                let room = usize::try_from(z.exp - self.etiny()).unwrap_or(usize::MAX);
                let add = (self.p - z.precision()).min(room);
                z.coeff = z.coeff.scale(add);
                z.exp -= add as i64;
            }
            self.flags |= c.flags | Status::INEXACT | Status::ROUNDED;
            if c.flags.contains(Status::SUBNORMAL) {
                self.flags |= Status::UNDERFLOW;
            }
            return z;
        }
        let args = Arg::new(&mag).zip(Arg::new(y));
        if let Some(z) = self.quick(args.map(|(x, y)| Op::Pow(neg, x, y)), false) {
            return z;
        }
        let extra = if (-1..=0).contains(&x.adjusted()) {
            x.precision()
        } else {
            0
        };
        if y.adjusted() > extra as i64 + 20 {
            return self.extreme(neg, (mag > Decimal::ONE) ^ y.neg);
        }
        if let Some(z) = self.long_power(&mag, y, neg) {
            return z;
        }
        // The exponent multiplies the absolute error of the logarithm.
        let order = usize::try_from(y.adjusted()).unwrap_or(0);
        let room = MATH_PLACES.saturating_sub(self.p + 32);
        let extra = (Self::near_one(&mag) + order).min(room);
        let Some(w) = self.math_work(extra) else {
            return Decimal::NAN;
        };
        let t = w.mul(&w.ln(&mag), &w.fixed(y));
        if w.below(&t, self.p + 4) {
            // The deviation from one is below every retained digit. Its
            // direction still distinguishes predecessor, one and successor.
            let inward = (mag < Decimal::ONE) ^ y.neg;
            let delta = Decimal::raw(neg ^ inward, Small(1), -(self.p as i64) - 3);
            return self.add(&Decimal::ONE.with_sign(neg), &delta);
        }
        let mut z = w.exp(&t);
        if !self.certain(&z) {
            let w = Work::new(self.p + self.retry(extra, &[&mag, y]) + 32);
            z = self.settle(w.exp(&w.mul(&w.ln(&mag), &w.fixed(y))));
        }
        self.approximate(z.with_sign(neg), false)
    }
}

impl Context {
    /// Euclidean norm computed from the sum of squared coefficients.
    pub fn hypot(&mut self, x: &impl DecimalOperand, y: &impl DecimalOperand) -> Decimal {
        self.norm(&x.as_decimal(), &y.as_decimal())
    }

    /// Align exact squares or bound the contribution of a distant operand.
    fn norm(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        if x.is_signaling() || y.is_signaling() {
            return self.nan(&[x, y]).unwrap_or(Decimal::NAN);
        }
        if x.is_infinite() || y.is_infinite() {
            return Decimal::INFINITY;
        }
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let (a, b) = if x.cmp_mag(y).is_lt() { (y, x) } else { (x, y) };
        if b.is_zero() {
            return self.round(&a.abs());
        }
        let aa = Decimal::raw(false, a.coeff.square(), 2 * a.exp);
        let bb = Decimal::raw(false, b.coeff.square(), 2 * b.exp);
        let e = aa.exp.min(bb.exp);
        // Both the alignment and the magnitude must be out of reach. b may
        // be comparable to a while carrying many more fractional digits.
        let unit = a.exp.min(a.adjusted() - self.p as i64) - 4;
        if aa.exp - e > 2 * (a.precision() + self.p) as i64
            && 2 * (b.adjusted() + 1) - a.adjusted() <= unit
        {
            if self.exact {
                return self.limit();
            }
            let eps = Decimal::raw(false, Small(1), a.exp.min(a.adjusted() - self.p as i64) - 4);
            let mut c = self.with_rounding(Rounding::HalfEven);
            let z = c.add(&a.abs(), &eps);
            self.flags = c.flags;
            return z;
        }
        let m = aa
            .coeff
            .scale((aa.exp - e) as usize)
            .add(&bb.coeff.scale((bb.exp - e) as usize));
        self.sqrt(&Decimal::raw(false, m, e))
    }
}
