//! Trigonometric functions and argument reduction in radians.

use num_integer::Integer;
use num_traits::ToPrimitive;

use super::Work;
use crate::{BigInt, Context, Decimal, DecimalOperand, Small, Status};

impl Work {
    /// atan(z) after reduction to |z| < 1. For pi use Machin's identity.
    fn atan_series(&self, z: BigInt) -> BigInt {
        let step = -self.mul(&z, &z);
        let mut a = z.clone();
        let mut sum = z;
        for i in 1u64.. {
            a = self.mul(&a, &step);
            let delta = &a / (2 * i + 1);
            if delta == BigInt::ZERO {
                break;
            }
            sum += delta;
        }
        sum
    }

    /// Evaluate Machin's formula at the working scale.
    fn pi(&self) -> BigInt {
        self.atan_series(&self.unit / 5) * 16 - self.atan_series(&self.unit / 239) * 4
    }

    /// Evaluate arctangent for a nonnegative fixed-point argument.
    fn atan_pos(&self, mut z: BigInt, pi: &BigInt) -> BigInt {
        let invert = z > self.unit;
        if invert {
            z = self.div(&self.unit, &z);
        }

        // tan(t/2) = tan(t)/(1+sqrt(1+tan(t)^2)).
        let k = self.places.isqrt().min(32);
        for _ in 0..k {
            z = self.div(
                &z,
                &(&self.unit + self.sqrt(&(&self.unit + self.mul(&z, &z)))),
            );
        }
        let v = self.atan_series(z) << k;
        if invert { pi / 2 - v } else { v }
    }

    /// Compute both functions after a single quadrant reduction.
    fn sin_cos(&self, x: &BigInt) -> (BigInt, BigInt) {
        let pi = self.pi();
        let half = &pi / 2u8;
        // Choose the nearest multiple of pi/2. The residual
        // lies in [-pi/4, pi/4], where both series converge
        // rapidly. Keep the quotient as a BigInt until the
        // quadrant is known, even for very large arguments.
        let q = (x + &pi / 4u8).div_floor(&half);
        let r = x - &q * &half;
        let step = -self.mul(&r, &r);
        let (mut s, mut c) = (r, self.unit.clone());
        let (mut a, mut b) = (s.clone(), c.clone());
        for n in 1u64.. {
            let j = 2 * n;
            b = self.mul(&b, &step) / ((j - 1) * j);
            a = self.mul(&a, &step) / (j * (j + 1));
            if a == BigInt::ZERO && b == BigInt::ZERO {
                break;
            }
            s += &a;
            c += &b;
        }
        match q.mod_floor(&BigInt::from(4)).to_u8() {
            Some(0) => (s, c),
            Some(1) => (c, -s),
            Some(2) => (-s, -c),
            _ => (-c, s),
        }
    }
}

/// Dispatch shared argument checks and reduction by function.
#[derive(Copy, Clone, Debug, PartialEq)]
enum Trig {
    /// Sine.
    Sin,
    /// Cosine.
    Cos,
    /// Tangent.
    Tan,
    /// Inverse sine.
    Asin,
    /// Inverse cosine.
    Acos,
    /// Inverse tangent.
    Atan,
}

impl Context {
    /// The circle constant at the configured precision.
    pub fn pi(&mut self) -> Decimal {
        let Some(w) = self.math_work(0) else {
            return Decimal::NAN;
        };
        self.approximate(w.decimal(w.pi()), false)
    }

    /// Sine of an angle in radians.
    pub fn sin(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig(&x.as_decimal(), Trig::Sin)
    }

    /// Cosine of an angle in radians.
    pub fn cos(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig(&x.as_decimal(), Trig::Cos)
    }

    /// Tangent of an angle in radians.
    pub fn tan(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig(&x.as_decimal(), Trig::Tan)
    }

    /// Inverse sine in radians.
    pub fn asin(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig(&x.as_decimal(), Trig::Asin)
    }

    /// Inverse cosine in radians.
    pub fn acos(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig(&x.as_decimal(), Trig::Acos)
    }

    /// Inverse tangent in radians.
    pub fn atan(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig(&x.as_decimal(), Trig::Atan)
    }

    /// Handle special values and choose enough places for argument reduction.
    fn trig(&mut self, x: &Decimal, kind: Trig) -> Decimal {
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_infinite() && kind != Trig::Atan {
            return self.invalid();
        }
        if matches!(kind, Trig::Asin | Trig::Acos) && x.abs() > Decimal::ONE {
            return self.invalid();
        }
        if kind == Trig::Acos && *x == Decimal::ONE {
            return Decimal::ZERO;
        }
        if x.is_zero() && kind != Trig::Acos {
            return if kind == Trig::Cos {
                Decimal::ONE
            } else {
                x.clone()
            };
        }
        let adj = x.adjusted();
        // For tiny x, |f(x) - x| < |x|^3 for these odd functions.
        // Only substitute a signed sticky tail if that bound lies below
        // the input quantum. A long mantissa can straddle a boundary.
        let below_quantum = 3 * (adj + 1) <= x.exp;
        if adj < -(self.p as i64) - 4 && kind != Trig::Acos && (kind == Trig::Cos || below_quantum)
        {
            // The first correction is too small to affect the retained digits
            // except at a boundary. Retain its sign for directed rounding.
            let base = if kind == Trig::Cos {
                Decimal::ONE
            } else {
                x.clone()
            };
            let neg = match kind {
                Trig::Cos => true,
                Trig::Sin | Trig::Atan => !x.neg,
                _ => x.neg,
            };
            let eps = Decimal::raw(
                neg,
                Small(1),
                base.exp.min(base.adjusted() - self.p as i64) - 4,
            );
            return self.add(&base, &eps);
        }
        let extra = match kind {
            Trig::Sin | Trig::Cos | Trig::Tan => {
                adj.unsigned_abs().saturating_add(x.precision() as u64)
            }
            Trig::Asin | Trig::Acos => {
                x.precision() as u64 + (-adj).max(0).min(self.p as i64 + 5) as u64
            }
            Trig::Atan => {
                (-adj).max(0) as u64
                    + if below_quantum {
                        0
                    } else {
                        x.precision() as u64
                    }
            }
        };
        let Some(w) = self.math_work(extra.min(100001) as usize) else {
            return Decimal::NAN;
        };
        let v = match kind {
            Trig::Sin | Trig::Cos | Trig::Tan => {
                let (s, c) = w.sin_cos(&w.fixed(x));
                if kind == Trig::Cos {
                    c
                } else if kind == Trig::Sin {
                    s
                } else if c == BigInt::ZERO {
                    return self.limit();
                } else {
                    w.div(&s, &c)
                }
            }
            Trig::Asin | Trig::Acos | Trig::Atan => {
                let pi = w.pi();
                let half = &pi / 2u8;
                let mut angle = if kind == Trig::Atan {
                    if x.is_infinite() || adj > w.places as i64 {
                        half.clone()
                    } else {
                        w.atan_pos(w.fixed(&x.abs()), &pi)
                    }
                } else {
                    let t = w.fixed(&x.abs());
                    let b = w.sqrt(&(&w.unit - w.mul(&t, &t)));
                    if b == BigInt::ZERO {
                        half.clone()
                    } else {
                        w.atan_pos(w.div(&t, &b), &pi)
                    }
                };
                if x.neg {
                    angle = -angle;
                }
                if kind == Trig::Acos {
                    half - angle
                } else {
                    angle
                }
            }
        };
        self.approximate(w.decimal(v), false)
    }

    /// Returns the angle of the point `(x, y)` in radians.
    ///
    /// The arguments follow the `atan2(y, x)` convention. The sign
    /// of `y` distinguishes the two sides of the negative real
    /// axis, even when `y` is zero.
    pub fn atan2(&mut self, y: &impl DecimalOperand, x: &impl DecimalOperand) -> Decimal {
        self.polar_angle(&y.as_decimal(), &x.as_decimal())
    }

    /// Choose a quadrant before reducing the ratio to a nonnegative argument.
    fn polar_angle(&mut self, y: &Decimal, x: &Decimal) -> Decimal {
        if let Some(n) = self.nan(&[y, x]) {
            return n;
        }
        if (y.is_zero() || x.is_infinite() && !y.is_infinite()) && !x.neg {
            return Decimal::ZERO.with_sign(y.neg);
        }
        let Some(w) = self.math_work(0) else {
            return Decimal::NAN;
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
                    if c.status().contains(Status::INEXACT) {
                        return self.div(y, x);
                    }
                    return self.atan(&ratio.with_sign(y.neg));
                } else {
                    w.atan_pos(w.fixed(&ratio), &pi)
                }
            };
            if x.neg { pi - t } else { t }
        };
        self.approximate(w.decimal(a).with_sign(y.neg), false)
    }
}
