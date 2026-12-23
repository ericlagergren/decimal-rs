use crate::{Context, Decimal as D, Rounding as R, Small, Status as S};

impl Context {
    /// Square root. Uses integer square root and a guard digit plus exact remainder.
    pub fn sqrt(&mut self, x: &D) -> D {
        self.sqrt_with(x, R::HalfEven)
    }
    fn sqrt_with(&mut self, x: &D, rounding: R) -> D {
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_zero() {
            return self.finish(D::raw(x.neg, Small(0), x.exp.div_euclid(2)), false);
        }
        if x.neg {
            return self.invalid();
        }
        if x.is_infinite() {
            return x.clone();
        }
        let mut m = x.coeff.scale(x.exp.rem_euclid(2) as usize);
        let mut e = x.exp.div_euclid(2);
        let initial = m.digits().div_ceil(2);
        let shift = if self.exact {
            0
        } else {
            (self.p + 1).saturating_sub(initial)
        };
        m = m.scale(shift * 2);
        let mut root = match &m {
            Small(n) => Small(n.isqrt()),
            _ => m.big().sqrt().into(),
        };
        let sticky = root.mul(&root) != m;
        if self.exact && sticky {
            return self.invalid();
        }
        e -= shift as i64;
        if !sticky {
            e += root.strip(shift) as i64
        }
        let mode = self.rounding;
        self.rounding = rounding;
        let old = self.flags;
        let z = self.finish(D::raw(false, root, e), sticky);
        if !sticky && !z.is_nan() && z.coeff.mul(&z.coeff) == m {
            self.flags = (self.flags & !S::ROUNDED) | old
        }
        self.rounding = mode;
        z
    }
}

use crate::{coeff::ten, BigInt as I, MAX_EXPONENT};
use num_integer::Integer;
use num_traits::{Signed, ToPrimitive};

// Integer fixed-point workspace. One unit is 10^-places. Only the final
// conversion back to Decimal uses the caller's exponent limits or flags.
struct Work {
    unit: I,
    places: usize,
}
impl Work {
    fn new(places: usize) -> Self {
        Self {
            unit: ten(places).into(),
            places,
        }
    }
    fn fixed(&self, x: &D) -> I {
        let shift = x.exp + self.places as i64;
        let m = if shift < 0 {
            x.coeff.discard(-shift, false).0
        } else {
            x.coeff.scale(shift as usize)
        };
        let z = I::from(m.big());
        if x.neg {
            -z
        } else {
            z
        }
    }
    fn decimal(&self, v: I) -> D {
        let mut z = D::from(v);
        z.exp = -(self.places as i64);
        z
    }
    fn mul(&self, a: &I, b: &I) -> I {
        a * b / &self.unit
    }
    fn div(&self, a: &I, b: &I) -> I {
        a * &self.unit / b
    }
    fn sqrt(&self, a: &I) -> I {
        (a * &self.unit).sqrt()
    }
    // ln(m) = 2^(k+1) atanh((m^(1/2^k)-1)/(m^(1/2^k)+1)).
    fn ln_mantissa(&self, mut m: I) -> I {
        let k = (self.places.isqrt() + 1).min(64);
        for _ in 0..k {
            m = self.sqrt(&m)
        }
        let z = self.div(&(&m - &self.unit), &(&m + &self.unit));
        let z2 = self.mul(&z, &z);
        let mut a = z.clone();
        let mut sum = z;
        for i in 1u64.. {
            a = self.mul(&a, &z2);
            let delta = &a / (2 * i + 1);
            if delta == I::ZERO {
                break;
            }
            sum += delta
        }
        sum << (k + 1)
    }
    fn ln10(&self) -> I {
        self.ln_mantissa(&self.unit * 10)
    }
    fn ln(&self, x: &D, ln10: &I) -> I {
        let mut m = x.abs();
        let e = m.adjusted();
        m.exp -= e;
        self.ln_mantissa(self.fixed(&m)) + ln10 * e
    }
    fn exp(&self, x: &I, ln10: &I) -> D {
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
            if term == I::ZERO {
                break;
            }
            sum += &term
        }
        for _ in 0..k {
            sum = self.mul(&sum, &sum)
        }
        let mut z = self.decimal(sum);
        z.exp += power;
        z
    }
}
impl Context {
    fn check_math(&mut self, args: &[&D]) -> bool {
        if !self.restricted {
            return true;
        }
        if self.p > 999999 || self.emin < -999999 || self.emax > 999999 {
            self.flags |= S::INVALID_CONTEXT;
            return false;
        }
        if args
            .iter()
            .any(|x| x.is_finite() && !x.is_zero() && !(-1999997..=999999).contains(&x.adjusted()))
        {
            self.flags |= S::INVALID_OPERATION;
            return false;
        }
        true
    }
    fn math_work(&mut self, extra: usize) -> Option<Work> {
        let places = self.p.saturating_add(extra).saturating_add(32);
        if places > 100_000 || self.exact {
            self.flags |= S::INSUFFICIENT_STORAGE;
            None
        } else {
            Some(Work::new(places))
        }
    }
    fn approximate(&mut self, x: D, nearest: bool) -> D {
        let old = self.rounding;
        if nearest {
            self.rounding = R::HalfEven
        }
        self.flags |= S::INEXACT | S::ROUNDED;
        if !x.is_zero() && x.adjusted() < self.emin {
            self.flags |= S::UNDERFLOW
        }
        let z = self.finish(x, false);
        self.rounding = old;
        z
    }
    fn extreme(&mut self, neg: bool, large: bool) -> D {
        if large {
            self.overflow(neg)
        } else {
            self.finish(D::raw(neg, Small(1), self.etiny() - 2), false)
        }
    }
    /// Natural exponential, rounded to nearest with even ties.
    pub fn exp(&mut self, x: &D) -> D {
        if !self.check_math(&[x]) {
            return D::NAN;
        }
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_infinite() {
            return if x.neg { D::ZERO } else { D::INFINITY };
        }
        if x.is_zero() {
            return D::ONE;
        }
        if x.adjusted() > 18 {
            let r = self.rounding;
            self.rounding = R::HalfEven;
            let z = self.extreme(false, !x.neg);
            self.rounding = r;
            return z;
        }
        let Some(w) = self.math_work(0) else {
            return D::NAN;
        };
        self.approximate(w.exp(&w.fixed(x), &w.ln10()), true)
    }
    /// Euler's number.
    pub fn e(&mut self) -> D {
        self.exp(&D::ONE)
    }
    /// Natural logarithm.
    pub fn ln(&mut self, x: &D) -> D {
        self.logarithm(x, false)
    }
    /// Logarithm to base ten, exact for powers of ten when representable.
    pub fn log10(&mut self, x: &D) -> D {
        self.logarithm(x, true)
    }
    fn logarithm(&mut self, x: &D, base10: bool) -> D {
        if !self.check_math(&[x]) {
            return D::NAN;
        }
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_zero() {
            return -D::INFINITY;
        }
        if x.neg {
            return self.invalid();
        }
        if x.is_infinite() {
            return D::INFINITY;
        }
        if *x == D::ONE {
            return D::ZERO;
        }
        if base10 {
            let mut m = x.coeff.clone();
            m.strip(x.precision());
            if m == Small(1) {
                return self.round(&D::from(x.adjusted()));
            }
        }
        // Extra places retain cancellation in ln(1 + epsilon).
        let extra = if (-1..=0).contains(&x.adjusted()) {
            x.precision()
        } else {
            0
        };
        let Some(w) = self.math_work(extra) else {
            return D::NAN;
        };
        let ten = w.ln10();
        let v = w.ln(x, &ten);
        self.approximate(w.decimal(if base10 { w.div(&v, &ten) } else { v }), true)
    }
    /// Raises a number to a decimal power. Small integer powers use exact integer products.
    pub fn pow(&mut self, x: &D, y: &D) -> D {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        if y.is_zero() {
            return if x.is_zero() { self.invalid() } else { D::ONE };
        }
        let integral = y.is_integer();
        // decNumber's decGetInt reserves different sentinels at either end.
        // Powers outside its integer path use the restricted math checks.
        if self.restricted
            && !(integral
                && i64::try_from(y).is_ok_and(|n| (-1_999_999_997..=999_999_999).contains(&n)))
            && !self.check_math(&[x, y])
        {
            return D::NAN;
        }
        if x.neg && !x.is_zero() && !integral {
            return self.invalid();
        }
        let neg = x.neg && integral && y.exp <= 0 && y.coeff.discard(-y.exp, false).0.odd();
        if x.is_zero() || x.is_infinite() {
            return if x.is_zero() == y.neg {
                D::INFINITY
            } else {
                D::ZERO
            }
            .with_sign(neg);
        }
        let mag = x.abs();
        if y.is_infinite() && mag != D::ONE {
            return if (mag > D::ONE) ^ y.neg {
                D::INFINITY
            } else {
                D::ZERO
            };
        }
        if integral {
            if let Ok(n) = i64::try_from(y) {
                if n == 1 {
                    return self.round(x);
                }
                if n == -1 {
                    return self.div(&D::ONE, x);
                }
                // Keep integer powers exact when their size is comparable to
                // the requested precision. Avoid building unbounded products
                // for small-precision requests with enormous integer exponents.
                let work_limit = (self.p as u64 * 4).clamp(50_000, crate::MAX_PRECISION as u64);
                if n.unsigned_abs() <= work_limit / x.precision() as u64 {
                    let exponent = (i128::from(x.exp) * i128::from(n.unsigned_abs()))
                        .clamp(-2 * i128::from(MAX_EXPONENT), 2 * i128::from(MAX_EXPONENT))
                        as i64;
                    let v = D::raw(
                        neg,
                        x.coefficient().pow(n.unsigned_abs() as u32).into(),
                        exponent,
                    );
                    return if n < 0 {
                        self.div(&D::ONE, &v)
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
                    D::raw(neg, Small(1).scale(places), adj - places as i64),
                    false,
                );
            }
        }
        if self.exact {
            return self.invalid();
        }
        if mag == D::ONE {
            return self.approximate(
                D::raw(false, Small(1).scale(self.p - 1), 1 - self.p as i64),
                false,
            );
        }
        if *y == D::new(5, 1) {
            let mut c = *self;
            c.flags = S::EMPTY;
            // Padding to the full power precision already places the result
            // below Etop. Do not signal a clamp on the intermediate root.
            c.clamp = false;
            let mut z = c.sqrt_with(x, self.rounding);
            if z.is_finite() && !z.is_zero() {
                let add = (self.p - z.precision()).min((z.exp - self.etiny()) as usize);
                z.coeff = z.coeff.scale(add);
                z.exp -= add as i64
            }
            self.flags |= c.flags | S::INEXACT | S::ROUNDED;
            if c.flags.contains(S::SUBNORMAL) {
                self.flags |= S::UNDERFLOW
            }
            return z;
        }
        let extra = if (-1..=0).contains(&x.adjusted()) {
            x.precision()
        } else {
            0
        };
        if y.adjusted() > extra as i64 + 20 {
            return self.extreme(neg, (mag > D::ONE) ^ y.neg);
        }
        let Some(w) = self.math_work(extra) else {
            return D::NAN;
        };
        let ten = w.ln10();
        let t = w.mul(&w.ln(&mag, &ten), &w.fixed(y));
        if t == I::ZERO {
            // The deviation from one is below the working quantum. Its
            // direction still distinguishes predecessor, one and successor.
            let delta = D::raw((mag < D::ONE) ^ y.neg, Small(1), -(self.p as i64) - 3);
            return self.add(&D::ONE, &delta);
        }
        let z = w.exp(&t, &ten).with_sign(neg);
        self.approximate(z, false)
    }
}

impl Work {
    // atan(z) after reduction to |z| < 1. For pi use Machin's identity.
    fn atan_series(&self, z: I) -> I {
        let step = -self.mul(&z, &z);
        let mut a = z.clone();
        let mut sum = z;
        for i in 1u64.. {
            a = self.mul(&a, &step);
            let delta = &a / (2 * i + 1);
            if delta == I::ZERO {
                break;
            }
            sum += delta
        }
        sum
    }
    fn pi(&self) -> I {
        self.atan_series(&self.unit / 5) * 16 - self.atan_series(&self.unit / 239) * 4
    }
    fn atan_pos(&self, mut z: I, pi: &I) -> I {
        let invert = z > self.unit;
        if invert {
            z = self.div(&self.unit, &z)
        }
        // tan(t/2) = tan(t)/(1+sqrt(1+tan(t)^2)).
        let k = self.places.isqrt().min(32);
        for _ in 0..k {
            z = self.div(
                &z,
                &(&self.unit + self.sqrt(&(&self.unit + self.mul(&z, &z)))),
            )
        }
        let v = self.atan_series(z) << k;
        if invert {
            pi / 2 - v
        } else {
            v
        }
    }
    fn sin_cos(&self, x: &I) -> (I, I) {
        let pi = self.pi();
        let half = &pi / 2u8;
        let q = (x + &pi / 4u8).div_floor(&half);
        let r = x - &q * &half;
        let step = -self.mul(&r, &r);
        let (mut s, mut c) = (r, self.unit.clone());
        let (mut a, mut b) = (s.clone(), c.clone());
        for n in 1u64.. {
            let j = 2 * n;
            b = self.mul(&b, &step) / ((j - 1) * j);
            a = self.mul(&a, &step) / (j * (j + 1));
            if a == I::ZERO && b == I::ZERO {
                break;
            }
            s += &a;
            c += &b
        }
        match q.mod_floor(&I::from(4)).to_u8() {
            Some(0) => (s, c),
            Some(1) => (c, -s),
            Some(2) => (-s, -c),
            _ => (-c, s),
        }
    }
}
#[derive(Clone, Copy, PartialEq)]
enum Trig {
    Sin,
    Cos,
    Tan,
    Asin,
    Acos,
    Atan,
}
impl Context {
    /// The circle constant at the configured precision.
    pub fn pi(&mut self) -> D {
        let Some(w) = self.math_work(0) else {
            return D::NAN;
        };
        self.approximate(w.decimal(w.pi()), false)
    }
    /// Sine of an angle in radians.
    pub fn sin(&mut self, x: &D) -> D {
        self.trig(x, Trig::Sin)
    }
    /// Cosine of an angle in radians.
    pub fn cos(&mut self, x: &D) -> D {
        self.trig(x, Trig::Cos)
    }
    /// Tangent of an angle in radians.
    pub fn tan(&mut self, x: &D) -> D {
        self.trig(x, Trig::Tan)
    }
    /// Inverse sine in radians.
    pub fn asin(&mut self, x: &D) -> D {
        self.trig(x, Trig::Asin)
    }
    /// Inverse cosine in radians.
    pub fn acos(&mut self, x: &D) -> D {
        self.trig(x, Trig::Acos)
    }
    /// Inverse tangent in radians.
    pub fn atan(&mut self, x: &D) -> D {
        self.trig(x, Trig::Atan)
    }
    fn trig(&mut self, x: &D, kind: Trig) -> D {
        use Trig::*;
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_infinite() && kind != Atan {
            return self.invalid();
        }
        if matches!(kind, Asin | Acos) && x.abs() > D::ONE {
            return self.invalid();
        }
        if kind == Acos && *x == D::ONE {
            return D::ZERO;
        }
        if x.is_zero() && kind != Acos {
            return if kind == Cos { D::ONE } else { x.clone() };
        }
        let adj = x.adjusted();
        // For tiny x, |f(x) - x| < |x|^3 for these odd functions.
        // Only substitute a signed sticky tail if that bound lies below
        // the input quantum. A long mantissa can straddle a boundary.
        let below_quantum = 3 * (adj + 1) <= x.exp;
        if adj < -(self.p as i64) - 4 && kind != Acos && (kind == Cos || below_quantum) {
            // The first correction is too small to affect the retained digits
            // except at a boundary. Retain its sign for directed rounding.
            let base = if kind == Cos { D::ONE } else { x.clone() };
            let neg = match kind {
                Cos => true,
                Sin | Atan => !x.neg,
                _ => x.neg,
            };
            let eps = D::raw(
                neg,
                Small(1),
                base.exp.min(base.adjusted() - self.p as i64) - 4,
            );
            return self.add(&base, &eps);
        }
        let extra = match kind {
            Sin | Cos | Tan => adj.unsigned_abs().saturating_add(x.precision() as u64),
            Asin | Acos => x.precision() as u64 + (-adj).max(0).min(self.p as i64 + 5) as u64,
            Atan => {
                (-adj).max(0) as u64
                    + if below_quantum {
                        0
                    } else {
                        x.precision() as u64
                    }
            }
        };
        let Some(w) = self.math_work(extra.min(100001) as usize) else {
            return D::NAN;
        };
        let v = match kind {
            Sin | Cos | Tan => {
                let (s, c) = w.sin_cos(&w.fixed(x));
                if kind == Cos {
                    c
                } else if kind == Sin {
                    s
                } else if c == I::ZERO {
                    return self.limit();
                } else {
                    w.div(&s, &c)
                }
            }
            Asin | Acos | Atan => {
                let pi = w.pi();
                let half = &pi / 2u8;
                let mut angle = if kind == Atan {
                    if x.is_infinite() || adj > w.places as i64 {
                        half.clone()
                    } else {
                        w.atan_pos(w.fixed(&x.abs()), &pi)
                    }
                } else {
                    let t = w.fixed(&x.abs());
                    let b = w.sqrt(&(&w.unit - w.mul(&t, &t)));
                    if b == I::ZERO {
                        half.clone()
                    } else {
                        w.atan_pos(w.div(&t, &b), &pi)
                    }
                };
                if x.neg {
                    angle = -angle
                }
                if kind == Acos {
                    half - angle
                } else {
                    angle
                }
            }
        };
        self.approximate(w.decimal(v), false)
    }
    /// Quadrant-aware angle in radians, preserving signed zeros.
    pub fn atan2(&mut self, y: &D, x: &D) -> D {
        if let Some(n) = self.nan(&[y, x]) {
            return n;
        }
        if (y.is_zero() || x.is_infinite() && !y.is_infinite()) && !x.neg {
            return D::ZERO.with_sign(y.neg);
        }
        let Some(w) = self.math_work(0) else {
            return D::NAN;
        };
        let pi = w.pi();
        let a = if y.is_zero() || x.is_infinite() && !y.is_infinite() {
            pi
        } else if x.is_zero() || y.is_infinite() && !x.is_infinite() {
            pi / 2
        } else {
            let t = if x.is_infinite() && y.is_infinite() {
                &pi / 4
            } else {
                let mut c = Self {
                    p: w.places,
                    ..Self::DEFAULT
                };
                let ratio = c.div(&y.abs(), &x.abs());
                if ratio.adjusted() > w.places as i64 || ratio.is_infinite() {
                    &pi / 2
                } else if ratio.adjusted() < -(w.places as i64) && !x.neg {
                    if c.status().contains(S::INEXACT) {
                        return self.div(y, x);
                    }
                    return self.atan(&ratio.with_sign(y.neg));
                } else {
                    w.atan_pos(w.fixed(&ratio), &pi)
                }
            };
            if x.neg {
                pi - t
            } else {
                t
            }
        };
        self.approximate(w.decimal(a).with_sign(y.neg), false)
    }
    /// Euclidean norm computed from the sum of squared coefficients.
    pub fn hypot(&mut self, x: &D, y: &D) -> D {
        if x.is_signaling() || y.is_signaling() {
            return self.nan(&[x, y]).unwrap_or(D::NAN);
        }
        if x.is_infinite() || y.is_infinite() {
            return D::INFINITY;
        }
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let (a, b) = if x.cmp_mag(y).is_lt() { (y, x) } else { (x, y) };
        if b.is_zero() {
            return self.round(&a.abs());
        }
        let aa = D::raw(false, a.coeff.mul(&a.coeff), 2 * a.exp);
        let bb = D::raw(false, b.coeff.mul(&b.coeff), 2 * b.exp);
        let e = aa.exp.min(bb.exp);
        if aa.exp - e > 2 * (a.precision() + self.p) as i64 {
            if self.exact {
                return self.limit();
            }
            let eps = D::raw(false, Small(1), a.exp.min(a.adjusted() - self.p as i64) - 4);
            let mut c = self.with_rounding(R::HalfEven);
            let z = c.add(&a.abs(), &eps);
            self.flags = c.flags;
            return z;
        }
        let m = aa
            .coeff
            .scale((aa.exp - e) as usize)
            .add(&bb.coeff.scale((bb.exp - e) as usize));
        self.sqrt(&D::raw(false, m, e))
    }
}
