//! Guarded arbitrary-precision error functions.
use num_traits::{Signed, ToPrimitive};

use super::Work;
use crate::{BigInt, Context, Decimal, DecimalOperand};

impl Work {
    /// Evaluate erf(x)/x directly. Factoring out x preserves tiny inputs.
    fn erf_factor(&self, z: &BigInt) -> BigInt {
        let mut term = self.one();
        let mut sum = term.clone();
        for n in 1u64.. {
            term = -self.mul(&term, z) / n;
            let part = &term / (2 * n + 1);
            if part == BigInt::ZERO {
                break;
            }
            sum += part;
        }
        self.div(&(sum * 2), &self.sqrt(&self.pi()))
    }

    /// Evaluate the positive tail without subtracting from one.
    /// Here z=x² >= p+32. With m=p+32 and 8m levels the relative
    /// width factor is at most 1/binomial(10m,2m) <= 5^(-2m).
    fn positive_tail(&self, x: &BigInt, z: &BigInt) -> Decimal {
        let mut d = x.clone();
        let unit = self.one();
        for k in (1..=8 * self.places).rev() {
            d = x + self.div(&(&unit * k), &(d * 2));
        }
        let exp = self.exp(&-z);
        let scale = self.div(&unit, &self.mul(&self.sqrt(&self.pi()), &d));
        // An integer times a fraction keeps the exponent of the integer.
        let mut value = Decimal::from(self.mul(&BigInt::from(exp.coefficient()), &scale));
        value.exp = exp.exp;
        value
    }
}

impl Context {
    /// Gaussian error function. Irrational results use guard digits.
    pub fn erf(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.gaussian(&x.as_decimal(), false)
    }
    /// Complementary error function with a separate positive-tail path.
    pub fn erfc(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.gaussian(&x.as_decimal(), true)
    }

    /// Select the working precision before any expansion of the input.
    fn gaussian(&mut self, x: &Decimal, complement: bool) -> Decimal {
        if !self.check_math(&[x]) {
            return Decimal::NAN;
        }
        if let Some(q) = self.nan(&[x]) {
            return q;
        }
        if x.is_zero() {
            return if complement {
                Decimal::ONE
            } else {
                self.round(x)
            };
        }
        let direct_tail = complement && !x.neg;
        let limit = if complement {
            Decimal::from(if x.neg { 2 } else { 0 })
        } else {
            Decimal::ONE.with_sign(x.neg)
        };
        if x.is_infinite() {
            return limit;
        }
        if self.exact || self.p > 99_968 {
            return self.limit();
        }
        if complement && x.adjusted() < -(self.p as i64 + 5) {
            return self.near(&Decimal::ONE, !x.neg);
        }
        if x.adjusted() >= 10 {
            return if direct_tail {
                self.extreme(false, false)
            } else {
                self.near(&limit, complement || !x.neg)
            };
        }
        let Some(mut w) = self.math_work(0) else {
            return Decimal::NAN;
        };
        let mut a = w.fixed(x).abs();
        let mut z = w.mul(&a, &a);
        let square = (&z / w.one()).to_u64().unwrap_or(u64::MAX);
        if !direct_tail && square > 3 * (self.p as u64 + 8) {
            return self.near(&limit, complement || !x.neg);
        }
        if square >= w.places as u64 {
            let y = w.positive_tail(&a, &z);
            if direct_tail {
                return self.approximate(y, false);
            }
            let adjustment = if complement || !x.neg { -y } else { y };
            return self.add(&limit, &adjustment);
        }
        if direct_tail {
            // Cancellation in 1-erf(x) costs about x²/log(10) digits.
            let Some(extra) = self.math_work(square as usize / 2 + 4) else {
                return Decimal::NAN;
            };
            w = extra;
            a = w.fixed(x).abs();
            z = w.mul(&a, &a);
        }
        let factor = w.erf_factor(&z);
        if complement {
            let v = w.mul(&a, &factor);
            let y = if x.neg { w.one() + v } else { w.one() - v };
            self.approximate(w.decimal(&y), false)
        } else {
            let k = w.decimal(&factor);
            let y = Decimal::raw(x.neg, x.coeff.mul(&k.coeff), x.exp + k.exp);
            self.approximate(y, false)
        }
    }
}
