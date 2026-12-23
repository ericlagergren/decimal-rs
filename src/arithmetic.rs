use crate::{BigUint, Context, Decimal as D, Rounding as R, Small, Status as S, MAX_PRECISION};
use core::cmp::Ordering;
use num_integer::Integer;

impl Context {
    /// Unary plus, with context rounding.
    pub fn plus(&mut self, x: &D) -> D {
        let mut z = self.round(x);
        if x.is_zero() && self.rounding != R::Floor {
            z.neg = false
        }
        z
    }
    /// Unary minus, with context rounding.
    pub fn minus(&mut self, x: &D) -> D {
        if x.is_nan() {
            return self.round(x);
        }
        self.plus(&-x)
    }
    /// Absolute value, with context rounding.
    pub fn abs(&mut self, x: &D) -> D {
        if x.is_nan() {
            self.round(x)
        } else {
            self.round(&x.abs())
        }
    }
    /// Adds two values.
    pub fn add(&mut self, x: &D, y: &D) -> D {
        self.sum(x, y, false)
    }
    /// Subtracts the second operand.
    pub fn sub(&mut self, x: &D, y: &D) -> D {
        self.sum(x, y, true)
    }
    fn sum(&mut self, x: &D, y: &D, subtract: bool) -> D {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let ys = y.neg ^ subtract;
        if x.is_infinite() || y.is_infinite() {
            if x.is_infinite() && y.is_infinite() && x.neg != ys {
                return self.invalid();
            }
            return D::INFINITY.with_sign(if x.is_infinite() { x.neg } else { ys });
        }
        // Equal scales need neither alignment nor an adjusted exponent.
        if x.exp == y.exp {
            let (negative, coeff) = if x.neg == ys {
                (x.neg, x.coeff.add(&y.coeff))
            } else {
                match x.coeff.cmp(&y.coeff) {
                    Ordering::Less => (ys, y.coeff.sub(&x.coeff)),
                    Ordering::Equal => (self.rounding == R::Floor, Small(0)),
                    Ordering::Greater => (x.neg, x.coeff.sub(&y.coeff)),
                }
            };
            return self.finish(D::raw(negative, coeff, x.exp), false);
        }
        let (a, b, sign) = if x.cmp_mag(y) == Ordering::Less {
            (y, x, ys)
        } else {
            (x, y, x.neg)
        };
        let opposite = x.neg != ys;
        let mut e = a.exp.min(b.exp);
        if a.is_zero() {
            return self.finish(
                D::raw(
                    if opposite {
                        self.rounding == R::Floor
                    } else {
                        sign
                    },
                    Small(0),
                    e,
                ),
                false,
            );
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
            self.rounding == R::Floor
        } else {
            sign
        };
        self.finish(D::raw(neg, coeff, e), false)
    }
    fn product(&mut self, x: &D, y: &D) -> D {
        let neg = x.neg ^ y.neg;
        if x.is_infinite() || y.is_infinite() {
            if x.is_zero() || y.is_zero() {
                return self.invalid();
            }
            return D::INFINITY.with_sign(neg);
        }
        D::raw(neg, x.coeff.mul(&y.coeff), x.exp + y.exp)
    }
    /// Multiplies two values.
    pub fn mul(&mut self, x: &D, y: &D) -> D {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let p = self.product(x, y);
        self.finish(p, false)
    }
    /// Computes `x * y + z` without rounding the product.
    pub fn fma(&mut self, x: &D, y: &D, z: &D) -> D {
        if (x.is_infinite() && y.is_zero()) || (x.is_zero() && y.is_infinite()) {
            return self.invalid();
        }
        if let Some(n) = self.nan(&[x, y, z]) {
            return n;
        }
        let p = self.product(x, y);
        self.add(&p, z)
    }
    /// Divides with a single rounding step, including subnormal quotients.
    pub fn div(&mut self, x: &D, y: &D) -> D {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let neg = x.neg ^ y.neg;
        if x.is_infinite() && y.is_infinite() {
            return self.invalid();
        }
        if x.is_infinite() {
            return D::INFINITY.with_sign(neg);
        }
        if y.is_infinite() {
            self.flags |= S::CLAMPED;
            return D::raw(neg, Small(0), self.etiny());
        }
        if y.is_zero() {
            if x.is_zero() {
                self.flags |= S::DIVISION_UNDEFINED;
                return self.invalid();
            }
            self.flags |= S::DIVISION_BY_ZERO;
            return D::INFINITY.with_sign(neg);
        }
        let exp = x.exp - y.exp;
        if x.is_zero() {
            return self.finish(D::raw(neg, Small(0), exp), false);
        }
        if y.coeff == Small(1) {
            return self.finish(D::raw(neg, x.coeff.clone(), exp), false);
        }
        if let Small(d) = y.coeff {
            if let Some((q, places)) = x.coeff.terminating(d) {
                return self.finish(D::raw(neg, q, exp - i64::from(places)), false);
            }
        } else if let (crate::Coeff::Large(a), crate::Coeff::Large(b)) = (&x.coeff, &y.coeff) {
            // For high precision, try a single unscaled division before
            // constructing a much larger scaled dividend.
            if self.p >= 128 && a >= b {
                let (q, r) = a.div_rem(b);
                if r == BigUint::ZERO {
                    return self.finish(D::raw(neg, q.into(), exp), false);
                }
            }
        }
        if self.exact {
            let (mut a, mut b) = (x.coefficient(), y.coefficient());
            let g = a.gcd(&b);
            a /= &g;
            b /= g;
            let twos = b.trailing_zeros().unwrap_or(0) as usize;
            b >>= twos;
            let mut fives = 0;
            while &b % 5u8 == BigUint::ZERO {
                b /= 5u8;
                fives += 1
            }
            if b != BigUint::from(1u8) {
                return self.invalid();
            }
            let k = twos.max(fives);
            if k > MAX_PRECISION {
                return self.limit();
            }
            a <<= k - twos;
            a *= BigUint::from(5u8).pow((k - fives) as u32);
            return self.finish(D::raw(neg, a.into(), exp - k as i64), false);
        }
        // Scale for at least one guard digit. An exact division may shed
        // only the zeros introduced by the scaling, preserving the preferred exponent.
        let shift = self.p as i64 + 1 + y.precision() as i64 - x.precision() as i64;
        let (mut q, r) = if shift >= 0 {
            x.coeff.scaled_div(&y.coeff, shift as usize)
        } else {
            x.coeff.div_rem(&y.coeff.scale((-shift) as usize))
        };
        let mut e = exp - shift;
        if r == Small(0) && shift > 0 {
            e += q.strip(shift as usize) as i64
        }
        self.finish(D::raw(neg, q, e), r != Small(0))
    }
    /// Truncating quotient with exponent zero.
    pub fn div_int(&mut self, x: &D, y: &D) -> D {
        self.quot_rem(x, y, false, true).0
    }
    /// Remainder with the sign of the dividend.
    pub fn rem(&mut self, x: &D, y: &D) -> D {
        self.quot_rem(x, y, false, false).1
    }
    /// Remainder after division rounded to nearest integer, ties to even.
    pub fn rem_near(&mut self, x: &D, y: &D) -> D {
        self.quot_rem(x, y, true, false).1
    }
    /// Computes the truncating quotient and remainder together.
    pub fn div_rem(&mut self, x: &D, y: &D) -> (D, D) {
        // Report the union of the quotient and remainder conditions.
        if x.is_finite() && !x.is_zero() && y.is_zero() {
            self.raise(S::DIVISION_BY_ZERO);
        }
        self.quot_rem(x, y, false, false)
    }
    fn quot_rem(&mut self, x: &D, y: &D, near: bool, only_q: bool) -> (D, D) {
        let both = |v: D| (v.clone(), v);
        if let Some(n) = self.nan(&[x, y]) {
            return both(n);
        }
        let neg = x.neg ^ y.neg;
        if x.is_infinite() && y.is_infinite() {
            return both(self.invalid());
        }
        if x.is_zero() && y.is_zero() {
            self.flags |= S::DIVISION_UNDEFINED;
            return both(self.invalid());
        }
        if x.is_infinite() || y.is_zero() {
            if only_q && y.is_zero() && x.is_finite() {
                self.flags |= S::DIVISION_BY_ZERO
            }
            return (
                D::INFINITY.with_sign(neg),
                if only_q { D::ZERO } else { self.invalid() },
            );
        }
        if y.is_infinite() {
            return (
                D::ZERO.with_sign(neg),
                if only_q { D::ZERO } else { self.round(x) },
            );
        }
        let delta = x.adjusted() - y.adjusted();
        if !x.is_zero() && delta > self.p as i64 {
            self.flags |= S::DIVISION_IMPOSSIBLE;
            return both(self.invalid());
        }
        let e = x.exp.min(y.exp);
        if x.is_zero() || delta < -1 || (!near && delta < 0) {
            let r = if only_q {
                D::ZERO
            } else if x.is_zero() {
                self.finish(D::raw(x.neg, Small(0), e), false)
            } else {
                self.add(x, &D::raw(x.neg, Small(0), e))
            };
            return (D::ZERO.with_sign(neg), r);
        }
        let a = x.coeff.scale((x.exp - e) as usize);
        let b = y.coeff.scale((y.exp - e) as usize);
        let (mut q, mut r) = a.div_rem(&b);
        let mut sign = x.neg;
        if near {
            let c = r.cmp(&b.sub(&r));
            if c.is_gt() || (c.is_eq() && q.odd()) {
                q = q.add(&Small(1));
                r = b.sub(&r);
                sign = !sign
            }
        }
        if q.digits() > self.p {
            self.flags |= S::DIVISION_IMPOSSIBLE;
            return both(self.invalid());
        }
        (
            D::raw(neg, q, 0),
            if only_q {
                D::ZERO
            } else {
                self.finish(D::raw(sign, r, e), false)
            },
        )
    }
    /// Rounds to a fixed number of decimal places. Negative scales round to tens, hundreds, etc.
    pub fn quantize(&mut self, x: &D, scale: i64) -> D {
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
            return self.finish(D::raw(x.neg, Small(0), e), false);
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
            q = q.add(&Small(1))
        }
        let z = D::raw(x.neg, q, e);
        if z.precision() > self.p || z.adjusted() > self.emax {
            return self.invalid();
        }
        if e > x.exp {
            self.flags |= S::ROUNDED
        }
        if inexact {
            self.flags |= S::INEXACT
        }
        self.finish(z, false)
    }
    /// Rounds to the quantum of a second value.
    pub fn quantize_like(&mut self, x: &D, y: &D) -> D {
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
    pub fn round_to_int(&mut self, x: &D) -> D {
        self.integral(x, self.rounding, true)
    }
    /// Rounds to an integer without raising Inexact or Rounded.
    pub fn integral_value(&mut self, x: &D) -> D {
        self.integral(x, self.rounding, false)
    }
    /// Greatest integer no larger than the operand.
    pub fn floor(&mut self, x: &D) -> D {
        self.integral(x, R::Floor, false)
    }
    /// Least integer no smaller than the operand.
    pub fn ceil(&mut self, x: &D) -> D {
        self.integral(x, R::Ceiling, false)
    }
    fn integral(&mut self, x: &D, r: R, signal: bool) -> D {
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.exp >= 0 {
            return x.clone();
        }
        let (mut q, lost, half) = x.coeff.discard(-x.exp, false);
        if lost && r.increment(x.neg, q.last(), half) {
            q = q.add(&Small(1))
        }
        if signal && !x.is_zero() {
            self.flags |= S::ROUNDED;
            if lost {
                self.flags |= S::INEXACT
            }
        }
        D::raw(x.neg, q, 0)
    }
    /// Rounds, then removes insignificant trailing zeros.
    pub fn reduce(&mut self, x: &D) -> D {
        let mut z = self.round(x);
        if z.is_zero() {
            z.exp = 0
        } else if z.is_finite() {
            z.exp += z.coeff.strip((self.etop() - z.exp) as usize) as i64
        }
        z
    }
    /// Next representable number toward positive infinity.
    pub fn next_plus(&mut self, x: &D) -> D {
        self.next(x, false)
    }
    /// Next representable number toward negative infinity.
    pub fn next_minus(&mut self, x: &D) -> D {
        self.next(x, true)
    }
    fn next(&mut self, x: &D, neg: bool) -> D {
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
        let mut c = self.with_rounding(if neg { R::Floor } else { R::Ceiling });
        let z = c.round(x);
        if z != *x {
            return z;
        }
        let step = D::raw(neg, Small(1), self.etiny() - 1);
        c.add(&z, &step)
    }
    /// Advances one representable value toward a target.
    pub fn next_toward(&mut self, x: &D, y: &D) -> D {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        if x == y {
            return x.copy_sign(y);
        }
        let z = self.next(x, x > y);
        if z.is_infinite() {
            self.flags |= S::OVERFLOW | S::INEXACT | S::ROUNDED
        } else if z.is_zero() || z.adjusted() < self.emin {
            self.flags |= S::UNDERFLOW | S::SUBNORMAL | S::INEXACT | S::ROUNDED;
            if z.is_zero() {
                self.flags |= S::CLAMPED
            }
        }
        z
    }
}

impl D {
    /// Removes trailing fractional zeros, or all trailing zeros for a positive exponent.
    pub fn trim(&self) -> D {
        let mut z = self.clone();
        if z.is_zero() {
            z.exp = 0
        } else if z.is_finite() {
            let limit = if z.exp > 0 {
                z.precision()
            } else {
                (-z.exp) as usize
            };
            z.exp += z.coeff.strip(limit) as i64
        }
        z
    }
}
impl Context {
    /// Quantizes using the numerical value of the second operand as the exponent.
    pub fn rescale(&mut self, x: &D, y: &D) -> D {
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
