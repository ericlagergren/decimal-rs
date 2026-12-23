//! Real gamma at caller-selected precision.
use alloc::vec::Vec;

use num_traits::Signed;

use super::Work;
use crate::{BigInt, BigUint, Context, Decimal, DecimalOperand, MAX_PRECISION, Status};

/// Balanced integer product of [lo, hi).
fn factorial(lo: u32, hi: u32) -> BigUint {
    if hi - lo <= 16 {
        return (lo..hi).map(BigUint::from).product();
    }
    let mid = lo + (hi - lo) / 2;
    factorial(lo, mid) * factorial(mid, hi)
}

impl Work {
    /// Stirling correction for z >= places. Normalize the absolute
    /// Bernoulli coefficients by (2π)^(2k)/(2k)!. The generating function
    /// F(t) = (t/2) cot(t/2) satisfies t F' = F - F² - t²/4.
    /// After rescaling, a1 = π²/3 and (2k+1) ak = Σ ai a(k-i).
    fn correction(&self, z: &BigInt, pi: &BigInt) -> BigInt {
        let square = self.mul(pi, pi);
        let mut coefficients = Vec::new();
        let mut weight = self.div(&self.unit, &(self.mul(&square, z) * 4));
        let denominator = self.mul(&square, &self.mul(z, z)) * 4;
        let mut sum = BigInt::ZERO;
        // The weight ratio is (2k-1)*2k/(2πz)^2. At k=places
        // the prefix product is below one workspace unit.
        for k in 1..=self.places {
            if weight == BigInt::ZERO {
                break;
            }
            let a = if k == 1 {
                &square / 3
            } else {
                let s: BigInt = coefficients
                    .iter()
                    .zip(coefficients.iter().rev())
                    .map(|(u, v)| self.mul(u, v))
                    .sum();
                s / (2 * k + 1)
            };
            let term = self.mul(&a, &weight);
            if k % 2 == 1 {
                sum += term;
            } else {
                sum -= term;
            }
            coefficients.push(a);
            weight = self.div(&(weight * (2 * k - 1) * (2 * k)), &denominator);
        }
        sum
    }

    /// Raise the argument by integer steps. Normalize the accumulated
    /// recurrence factor so its allocation remains proportional to precision.
    fn log_gamma_one_plus(&self, a: BigInt, pi: &BigInt, ln10: &BigInt) -> BigInt {
        let mut z = a + &self.unit;
        let mut product = self.unit.clone();
        let mut shift = 0u64;
        let target = &self.unit * self.places;
        let threshold = &self.unit * 1_000_000u32;
        while z < target {
            product = self.mul(&product, &z);
            if product >= threshold {
                product /= 1_000_000u32;
                shift += 6;
            }
            z += &self.unit;
        }
        let log_z = self.ln(&self.decimal(z.clone()), ln10);
        let main = self.mul(&(&z - &self.unit / 2), &log_z) - &z;
        main + self.ln_mantissa(pi * 2) / 2 + self.correction(&z, pi)
            - self.ln(&self.decimal(product), ln10)
            - ln10 * shift
    }
}

impl Context {
    /// Real gamma function. Signed zero signals division by zero. Negative
    /// integers and negative infinity signal invalid operation. The noninteger
    /// path uses guard digits and at most 4096 requested digits because its
    /// coefficient workspace grows quadratically with precision.
    pub fn gamma(&mut self, x: &impl DecimalOperand) -> Decimal {
        let x = x.as_decimal();
        if !self.check_math(&[&x]) {
            return Decimal::NAN;
        }
        if let Some(n) = self.nan(&[&x]) {
            return n;
        }
        if x.is_zero() {
            self.raise(Status::DIVISION_BY_ZERO);
            return Decimal::INFINITY.with_sign(x.neg);
        }
        if x.is_infinite() {
            return if x.neg {
                self.invalid()
            } else {
                Decimal::INFINITY
            };
        }
        if x.is_integer() {
            if x.neg {
                return self.invalid();
            }
            if let Ok(n) = u32::try_from(x.as_ref())
                && n as usize <= self.p.saturating_add(128)
            {
                // The largest half alone can exceed the expansion budget.
                let half = n / 2;
                if half > 0 && u64::from(half) * u64::from(half.ilog10()) > MAX_PRECISION as u64 {
                    return self.limit();
                }
                let value = Decimal::from(factorial(1, n));
                if value.precision() > MAX_PRECISION {
                    return self.limit();
                }
                return self.round(&value);
            }
        }
        if self.exact || self.p > 4096 {
            return self.limit();
        }
        if x.adjusted() >= 18 {
            if !x.neg {
                return self.overflow(false);
            }
            let negative = !x.coeff.discard(-x.exp, false).0.odd();
            return self.extreme(negative, false);
        }
        let Some(w) = self.math_work(16) else {
            return Decimal::NAN;
        };
        let pi = w.pi();
        let ln10 = w.ln10();
        let g = w.log_gamma_one_plus(w.fixed(&x).abs(), &pi, &ln10);
        let (log, neg) = if x.neg {
            let mut guard = Self {
                p: w.places,
                ..Self::DEFAULT
            };
            let sine = guard.sin_pi(x.as_ref());
            if !sine.is_finite() || sine.is_zero() {
                return self.limit();
            }
            (w.ln_mantissa(pi) - w.ln(&sine, &ln10) - g, sine.neg)
        } else {
            (g - w.ln(&x, &ln10), false)
        };
        let value = w.exp(&log, &ln10).with_sign(neg);
        self.approximate(value, false)
    }
}
