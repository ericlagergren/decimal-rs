//! Guarded arbitrary-precision error functions.
use num_traits::{Signed, ToPrimitive};

use super::Work;
use crate::{BigInt, Context, Decimal, DecimalOperand};

/// Levels of the tail fraction that leave a relative error below 2^-bits.
///
/// Level k contracts the relative width of an enclosure by k/(2z + k), since
/// the denominators are at least x = sqrt(z). The product over n levels is
/// 1 / binomial(2z + n, n). Its reciprocal is accumulated from below.
fn tail_levels(z: u64, bits: usize) -> u64 {
    // Fewer than 2^33 levels and terms leave room for one more factor. A
    // smaller z only asks for more levels.
    let twice = 2 * u128::from(z.min(1 << 32));
    let (mut n, mut width, mut used) = (0u64, 1u128 << 64, 0);
    while used <= bits {
        n += 1;
        width = width * (twice + u128::from(n)) / u128::from(n);
        let shift = 63 - width.leading_zeros() as usize;
        width >>= shift;
        used += shift;
    }
    n
}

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
    /// The caller passes z=x² and its integer part, which is at least the
    /// number of places. That takes about 1.4 levels per place, and larger
    /// arguments take fewer. The first enclosure starts at a relative width
    /// of n/2z, which the 64 bits beyond the places absorb.
    fn positive_tail(&self, x: &BigInt, z: &BigInt, square: u64) -> Decimal {
        let mut d = x.clone();
        let unit = self.one();
        for k in (1..=tail_levels(square, self.bits())).rev() {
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
            let y = w.positive_tail(&a, &z, square);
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

#[cfg(test)]
mod tests {
    use super::tail_levels;
    use crate::BigUint;

    /// Compare the bound with exact binomials.
    #[test]
    fn levels() {
        for bits in [65, 180, 400, 1000] {
            for z in [bits as u64 / 4, 300, 1600, 90_000, 1 << 32, u64::MAX] {
                let n = tail_levels(z, bits);
                let (mut binomial, mut before) = (BigUint::from(1u8), BigUint::ZERO);
                for k in 1..=n {
                    before = binomial.clone();
                    binomial = binomial * (2 * u128::from(z) + u128::from(k)) / k;
                }
                assert!(binomial.bits() > bits as u64, "{z} {bits}");
                // Truncation costs at most one level. A larger z is capped.
                if z <= 1 << 32 {
                    assert!(before.bits() <= bits as u64 + 1, "{z} {bits}");
                }
            }
        }
    }
}
