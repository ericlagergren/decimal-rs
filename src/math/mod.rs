//! Square roots, transcendental functions and Euclidean norms.

use num_integer::Integer;
use num_traits::{Signed, ToPrimitive};

use crate::{
    BigInt, Context, Decimal, DecimalOperand, MAX_EXPONENT, Rounding, Small, Status, coeff::ten,
};

mod extended;
mod gamma;
mod gaussian;
mod long;
mod phase;
mod trig;
pub(crate) mod window;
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
    /// use decimal::{Context, Decimal, Rounding};
    ///
    /// let mut ctx = Context::new(3)?.with_rounding(Rounding::Ceiling);
    /// assert_eq!(ctx.sqrt(&Decimal::from(2)), Decimal::new(141, 2));
    /// assert_eq!(ctx.sqrt(&Decimal::new(400, 2)).to_string(), "2.0");
    /// # Ok::<(), decimal::InvalidContext>(())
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
        if !sticky && !z.is_nan() && z.coeff.mul(&z.coeff) == m {
            self.flags = (self.flags & !Status::ROUNDED) | old;
        }
        self.rounding = mode;
        z
    }
}

/// Largest workspace, in decimal places including guard digits.
const MATH_PLACES: usize = 100_000;

/// Integer fixed-point workspace. One unit is 10^-places. Only the final
/// conversion back to Decimal uses the caller's exponent limits or flags.
#[derive(Debug)]
struct Work {
    /// Integer representing the real number one.
    unit: BigInt,
    /// Fractional digits carried by every scaled integer.
    places: usize,
}

impl Work {
    /// Choose a common scale once for all intermediate results.
    fn new(places: usize) -> Self {
        Self {
            unit: ten(places).into(),
            places,
        }
    }

    /// Convert to the working scale, truncating excess fractional digits.
    fn fixed(&self, x: &Decimal) -> BigInt {
        let shift = x.exp + self.places as i64;
        let m = if shift < 0 {
            x.coeff.discard(-shift, false).0
        } else {
            x.coeff.scale(shift as usize)
        };
        let z = BigInt::from(m.big());
        if x.neg { -z } else { z }
    }

    /// Remove the working scale exactly, before rounding in the destination
    /// context.
    fn decimal(&self, v: BigInt) -> Decimal {
        let mut z = Decimal::from(v);
        z.exp = -(self.places as i64);
        z
    }

    /// Multiply two scaled integers and restore the original scale.
    fn mul(&self, a: &BigInt, b: &BigInt) -> BigInt {
        a * b / &self.unit
    }

    /// Divide by a nonzero scaled integer, truncating toward zero.
    fn div(&self, a: &BigInt, b: &BigInt) -> BigInt {
        a * &self.unit / b
    }

    /// Compute the nonnegative root of a nonnegative scaled integer.
    fn sqrt(&self, a: &BigInt) -> BigInt {
        crate::Coeff::from((a * &self.unit).into_parts().1)
            .sqrt()
            .0
            .big()
            .into()
    }

    /// ln(m) = 2^(k+1) atanh((m^(1/2^k)-1)/(m^(1/2^k)+1)).
    fn ln_mantissa(&self, mut m: BigInt) -> BigInt {
        let k = (self.places.isqrt() + 1).min(64);
        for _ in 0..k {
            m = self.sqrt(&m);
        }
        let z = self.div(&(&m - &self.unit), &(&m + &self.unit));
        let z2 = self.mul(&z, &z);
        let mut a = z.clone();
        let mut sum = z;
        for i in 1u64.. {
            a = self.mul(&a, &z2);
            let delta = &a / (2 * i + 1);
            if delta == BigInt::ZERO {
                break;
            }
            sum += delta;
        }
        sum << (k + 1)
    }

    /// Evaluate the natural logarithm of ten at the working scale.
    fn ln10(&self) -> BigInt {
        self.ln_mantissa(&self.unit * 10)
    }

    /// Combine a normalized logarithm and its base-ten exponent contribution.
    fn ln(&self, x: &Decimal, ln10: &BigInt) -> BigInt {
        let mut m = x.abs();
        let e = m.adjusted();
        m.exp -= e;
        self.ln_mantissa(self.fixed(&m)) + ln10 * e
    }

    /// Reduce by ln(10), evaluate the exponential series and restore the
    /// exponent.
    fn exp(&self, x: &BigInt, ln10: &BigInt) -> Decimal {
        // Write x = power × ln(10) + r, with 0 <= r < ln(10).
        // Evaluate exp(r / 2^k) near zero, square k times,
        // then restore 10^power by adjusting the exponent.
        let (power, r) = x.div_mod_floor(ln10);
        let power = power
            .to_i64()
            .unwrap_or(if x.is_negative() { i64::MIN } else { i64::MAX })
            .clamp(-2 * MAX_EXPONENT, 2 * MAX_EXPONENT);
        let k = (self.places.isqrt() + 1).min(64);
        let r = r >> k;
        let mut sum = self.unit.clone();
        let mut term = sum.clone();
        for n in 1u64.. {
            term = self.mul(&term, &r) / n;
            if term == BigInt::ZERO {
                break;
            }
            sum += &term;
        }
        for _ in 0..k {
            sum = self.mul(&sum, &sum);
        }
        let mut z = self.decimal(sum);
        z.exp += power;
        z
    }
}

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

    /// Round a transcendental result to nearest. An approximation that lands
    /// within its estimated error of a midpoint is repeated with more places.
    /// The exact value is irrational, so more places eventually separate the
    /// two. At the workspace limit the last approximation is used, which is
    /// within one unit in the last place. `magnitude` is the adjusted exponent
    /// of the factor that multiplies the error of ln(10).
    fn nearest(
        &mut self,
        mut extra: usize,
        magnitude: i64,
        f: impl Fn(&Work) -> Decimal,
    ) -> Decimal {
        let Some(mut w) = self.math_work(extra) else {
            return Decimal::NAN;
        };
        loop {
            let z = f(&w);
            // Each repeated square root or squaring can double the error.
            // Allow a million units for the series and the final division.
            let halvings = (w.places.isqrt() + 1).min(64);
            let slack = halvings / 3 + 7 + usize::try_from(magnitude).unwrap_or(0);
            extra = extra.saturating_mul(2).saturating_add(self.p + 32);
            let places = self.p.saturating_add(extra).saturating_add(32);
            if places > MATH_PLACES || !self.near_midpoint(&z, slack) {
                return self.approximate(z, true);
            }
            w = Work::new(places);
        }
    }

    /// Whether an error of 10^slack in the coefficient could change the
    /// nearest result at this precision.
    fn near_midpoint(&self, z: &Decimal, slack: usize) -> bool {
        let digits = z.precision();
        let cut = (digits as i64 - self.p as i64).max(self.etiny() - z.exp);
        let Ok(cut) = usize::try_from(cut) else {
            return true;
        };
        if cut <= slack {
            return true;
        }
        if cut > digits + 1 {
            return false;
        }
        let half = ten(cut - 1) * 5u8;
        let tail = z.coefficient() % ten(cut);
        let distance = if tail > half {
            tail - half
        } else {
            half - tail
        };
        distance <= ten(slack)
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
        self.nearest(0, x.adjusted(), |w| w.exp(&w.fixed(x), &w.ln10()))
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

        if let Some(z) = self.long_logarithm(x, base10) {
            return z;
        }

        // Extra places retain cancellation in ln(1 + epsilon).
        let extra = if (-1..=0).contains(&x.adjusted()) {
            x.precision()
        } else {
            0
        };
        let magnitude = Decimal::from(x.adjusted()).adjusted();
        self.nearest(extra, magnitude, |w| {
            let ten = w.ln10();
            let v = w.ln(x, &ten);
            w.decimal(if base10 { w.div(&v, &ten) } else { v })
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
                    let v = Decimal::raw(
                        neg,
                        x.coefficient().pow(n.unsigned_abs() as u32).into(),
                        exponent,
                    );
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
        let Some(w) = self.math_work(extra) else {
            return Decimal::NAN;
        };
        let ten = w.ln10();
        let t = w.mul(&w.ln(&mag, &ten), &w.fixed(y));
        if t == BigInt::ZERO {
            // The deviation from one is below the working quantum. Its
            // direction still distinguishes predecessor, one and successor.
            let delta = Decimal::raw((mag < Decimal::ONE) ^ y.neg, Small(1), -(self.p as i64) - 3);
            return self.add(&Decimal::ONE, &delta);
        }
        let z = w.exp(&t, &ten).with_sign(neg);
        self.approximate(z, false)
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
        let aa = Decimal::raw(false, a.coeff.mul(&a.coeff), 2 * a.exp);
        let bb = Decimal::raw(false, b.coeff.mul(&b.coeff), 2 * b.exp);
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
