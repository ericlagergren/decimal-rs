//! Trigonometric functions and argument reduction in radians.

use num_integer::Integer;
use num_traits::Signed;

use super::{MATH_PLACES, Work};
use crate::{
    BigInt, BigUint, Context, Decimal, DecimalOperand, Small, Status,
    coeff::ten,
    elementary::{
        Trig as Component,
        approx::{Arg, Inverse, Op},
    },
};

/// A large radian argument reduced once for all three functions.
pub(crate) struct Reduced {
    /// Fractional digits, independent of the argument's exponent.
    places: usize,
    /// Signed sine in units of 10^-places.
    sin: BigInt,
    /// Signed cosine in units of 10^-places.
    cos: BigInt,
}

impl Reduced {
    /// Fractional digits of the workspace for a target precision.
    pub(super) fn places(precision: usize) -> Option<usize> {
        Some(precision.checked_add(160)?.max(256))
    }

    /// Preserve ample relative precision even after cancellation near an axis.
    pub(crate) fn new(neg: bool, coeff: &BigUint, exp: i64, precision: usize) -> Option<Self> {
        let places = Self::places(precision)?;
        let (q, offset) = super::phase::reduce(coeff, exp, places)?;
        let work = Work::new(places);
        let r = work.mul(&work.rescaled(&offset, places), &(work.pi() >> 1usize));
        let (sin, cos) = work.quadrant(&r, q);
        let sin = work.integer(&sin, places);
        Some(Self {
            places,
            sin: if neg { -sin } else { sin },
            cos: work.integer(&cos, places),
        })
    }

    /// Bound both components in absolute working units. The reduced phase
    /// loses <2 units including any input truncation. In Machin's formula
    /// the powers contract by <=1/25, so truncation costs <5 units per
    /// term including the last omitted tail. The two multipliers sum to
    /// 20. On |r| < 0.8 the Taylor recurrences contract by <1/2 and
    /// cost <8 units per term including
    /// truncating r^2. Each series stops in <= places+2 steps (after
    /// the first two terms each ratio is <1/10). Sine and cosine are
    /// 1-Lipschitz. Even at 100000 places this fits well inside 10^10.
    fn bounds(&self, op: Component) -> Option<(BigInt, BigInt)> {
        let e = 10_000_000_000u64;
        match op {
            Component::Sin => Some((&self.sin - e, &self.sin + e)),
            Component::Cos => Some((&self.cos - e, &self.cos + e)),
            Component::Tan => {
                let s = self.sin.abs();
                let c = self.cos.abs();
                if s <= e.into() || c <= e.into() {
                    return None;
                }
                let unit = BigInt::from(ten(self.places));
                let lo = ((&s - e) * &unit).div_floor(&(&c + e));
                let hi = ((s + e) * unit).div_ceil(&(c - e));
                Some(if self.sin.sign() == self.cos.sign() {
                    (lo, hi)
                } else {
                    (-hi, -lo)
                })
            }
        }
    }

    /// Round both endpoints with fresh flags. Reject any uncertainty in
    /// sign, last digit, quantum or status. Never leak speculative flags.
    pub(crate) fn round(&self, ctx: &mut Context, op: Component) -> Decimal {
        self.decide(ctx, op).unwrap_or_else(|| ctx.limit())
    }

    /// As `round`, leaving the context untouched on any uncertainty.
    pub(super) fn decide(&self, ctx: &mut Context, op: Component) -> Option<Decimal> {
        let (lo, hi) = self.bounds(op)?;
        let decimal = |v: BigInt| {
            let mut z = Decimal::from(v);
            z.exp = -(self.places as i64);
            z
        };
        ctx.enclosed(decimal(lo), decimal(hi), false)
    }
}

impl Work {
    /// Evaluate an inverse function of a finite operand in its domain, or
    /// the arctangent of an infinity.
    pub(super) fn arc(&self, x: &Decimal, kind: Trig) -> BigInt {
        let half = || self.pi() >> 1usize;
        let mut angle = if kind == Trig::Atan {
            if x.is_infinite() || x.adjusted() > self.places as i64 {
                half()
            } else {
                self.atan_pos(&self.fixed(&x.abs()))
            }
        } else {
            let t = self.fixed(&x.abs());
            let b = self.sqrt(&(self.one() - self.mul(&t, &t)));
            if b == BigInt::ZERO {
                half()
            } else {
                self.atan_pos(&self.div(&t, &b))
            }
        };
        if x.neg {
            angle = -angle;
        }
        if kind == Trig::Acos {
            half() - angle
        } else {
            angle
        }
    }
}

/// Extra decimal places of the first evaluation and the most that can help.
#[derive(Copy, Clone, Debug)]
struct Places {
    /// Places of the first evaluation.
    first: u64,
    /// Enough places for every input digit.
    full: u64,
}

/// Dispatch shared argument checks and reduction by function.
#[derive(Copy, Clone, Debug, PartialEq)]
pub(super) enum Trig {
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
        if let Some(z) = self.quick(Some(Op::Pi), false) {
            return z;
        }
        self.refined(0, &[], false, |w| Some(w.decimal(&w.pi())))
    }

    /// Sine of an angle in radians.
    pub fn sin(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig::<true>(&x.as_decimal(), Trig::Sin)
    }

    /// Cosine of an angle in radians.
    pub fn cos(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig::<true>(&x.as_decimal(), Trig::Cos)
    }

    /// Tangent of an angle in radians.
    pub fn tan(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig::<true>(&x.as_decimal(), Trig::Tan)
    }

    /// Sine and cosine in radians with the conditions of both calls.
    pub fn sin_cos(&mut self, x: &impl DecimalOperand) -> (Decimal, Decimal) {
        let x = x.as_decimal();
        if x.is_finite() && !x.is_zero() && x.adjusted() >= 1024 {
            let Some(pair) = self.reduce_large(&x) else {
                return (self.limit(), Decimal::NAN);
            };
            return (
                pair.round(self, Component::Sin),
                pair.round(self, Component::Cos),
            );
        }
        if let Some(pair) = self.shared_angle(&x) {
            return pair;
        }
        (
            self.trig::<true>(&x, Trig::Sin),
            self.trig::<true>(&x, Trig::Cos),
        )
    }

    /// Evaluate both functions once and round them separately. None leaves
    /// special values, tiny and long operands to [`Self::trig`].
    fn shared_angle(&mut self, x: &Decimal) -> Option<(Decimal, Decimal)> {
        if self.exact || !x.is_finite() || x.is_zero() || x.adjusted() < -(self.p as i64) - 4 {
            return None;
        }
        if self.p <= 70 {
            return self.quick_pair(Arg::new(x)?);
        }
        if self.is_long(x) {
            return None;
        }
        let places = Self::angle_places(x);
        let w = self.math_work(places.first.min(100_001) as usize)?;
        let (s, c) = w.sin_cos(&w.fixed(x));
        let (s, c) = (w.decimal(&s), w.decimal(&c));
        Some((
            self.finish_trig::<true>(x, Trig::Sin, places, s),
            self.finish_trig::<true>(x, Trig::Cos, places, c),
        ))
    }

    /// Extra places to reduce an angle in radians.
    fn angle_places(x: &Decimal) -> Places {
        let adj = x.adjusted();
        let full = adj.unsigned_abs().saturating_add(x.precision() as u64);
        // A small argument loses its leading zeros, and its correction lies
        // twice as many digits further down.
        let zeros = 3 * (-adj).max(0) as u64;
        Places {
            first: (adj.max(0) as u64 + zeros).min(full),
            full,
        }
    }

    /// Avoid carrying all the integer digits through Machin and Taylor.
    fn reduce_large(&self, x: &Decimal) -> Option<Reduced> {
        if self.exact || x.exp < -100_000 || x.adjusted() > crate::Bid256::EMAX {
            return None;
        }
        Reduced::new(x.neg, &x.coefficient(), x.exp, self.p)
    }

    /// Inverse sine in radians.
    pub fn asin(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig::<false>(&x.as_decimal(), Trig::Asin)
    }

    /// Inverse cosine in radians.
    pub fn acos(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig::<false>(&x.as_decimal(), Trig::Acos)
    }

    /// Inverse tangent in radians.
    pub fn atan(&mut self, x: &impl DecimalOperand) -> Decimal {
        self.trig::<false>(&x.as_decimal(), Trig::Atan)
    }

    /// Handle special values and choose enough places for argument reduction.
    fn trig<const DIRECT: bool>(&mut self, x: &Decimal, kind: Trig) -> Decimal {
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
        if DIRECT && adj >= 1024 {
            let Some(pair) = self.reduce_large(x) else {
                return self.limit();
            };
            let op = match kind {
                Trig::Sin => Component::Sin,
                Trig::Cos => Component::Cos,
                _ => Component::Tan,
            };
            return pair.round(self, op);
        }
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
        let op = Arg::new(x).map(|x| match kind {
            Trig::Sin => Op::Radians(Component::Sin, x),
            Trig::Cos => Op::Radians(Component::Cos, x),
            Trig::Tan => Op::Radians(Component::Tan, x),
            Trig::Asin => Op::Inverse(Inverse::Asin, x),
            Trig::Acos => Op::Inverse(Inverse::Acos, x),
            Trig::Atan => Op::Inverse(Inverse::Atan, x),
        });
        if x.is_finite()
            && x.abs() != Decimal::ONE
            && let Some(z) = self.quick(op, false)
        {
            return z;
        }
        if let Some(z) = self.long_trig::<DIRECT>(x, kind) {
            return z;
        }
        // The inverse functions lose the leading zeros in the same way.
        let zeros = 3 * (-adj).max(0) as u64;
        let places = match kind {
            Trig::Sin | Trig::Cos | Trig::Tan => Self::angle_places(x),
            Trig::Asin | Trig::Acos => {
                let full = x.precision() as u64 + (-adj).max(0).min(self.p as i64 + 5) as u64;
                Places {
                    first: (zeros + Self::near_one(x) as u64).min(full),
                    full,
                }
            }
            Trig::Atan => {
                let full = (-adj).max(0) as u64
                    + if below_quantum {
                        0
                    } else {
                        x.precision() as u64
                    };
                Places {
                    first: zeros.min(full),
                    full,
                }
            }
        };
        let Some(v) = self.trig_value(x, kind, places.first) else {
            return Decimal::NAN;
        };
        self.finish_trig::<DIRECT>(x, kind, places, v)
    }

    /// Repeat an evaluation that lost too many digits, and round it.
    fn finish_trig<const DIRECT: bool>(
        &mut self,
        x: &Decimal,
        kind: Trig,
        Places { first: extra, full }: Places,
        v: Decimal,
    ) -> Decimal {
        let adj = x.adjusted();
        // Near a multiple of pi/2 the result loses more digits, or for the
        // tangent its reciprocal does. Estimate how many from the first
        // evaluation and repeat it once.
        let order = if kind == Trig::Tan {
            v.adjusted().abs()
        } else {
            -v.adjusted()
        };
        let lost = order + adj.min(0);
        let v = if DIRECT && (v.is_zero() || lost > 8) && extra < full {
            let more = if v.is_zero() {
                full
            } else {
                (extra + lost as u64).min(full)
            };
            match self.trig_value(x, kind, more) {
                Some(v) => v,
                None => return Decimal::NAN,
            }
        } else {
            v
        };
        if kind == Trig::Tan && v.is_zero() {
            return self.limit();
        }
        if self.certain(&v) {
            return self.approximate(v, false);
        }
        let more = self.retry(extra as usize, &[x]) as u64;
        let v = self.trig_value(x, kind, more).unwrap_or(v);
        let v = self.settle(v);
        self.approximate(v, false)
    }

    /// Evaluate with a number of extra places before rounding. Zero means that
    /// the workspace is too short to separate the result from zero or a pole.
    fn trig_value(&mut self, x: &Decimal, kind: Trig, extra: u64) -> Option<Decimal> {
        let w = self.math_work(extra.min(100_001) as usize)?;
        let v = match kind {
            Trig::Sin | Trig::Cos | Trig::Tan => {
                let (s, c) = w.sin_cos(&w.fixed(x));
                if kind == Trig::Cos {
                    c
                } else if kind == Trig::Sin {
                    s
                } else if c == BigInt::ZERO {
                    // Too close to a pole for this workspace.
                    return Some(Decimal::ZERO);
                } else {
                    w.div(&s, &c)
                }
            }
            Trig::Asin | Trig::Acos | Trig::Atan => w.arc(x, kind),
        };
        Some(w.decimal(&v))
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
        if y.is_finite() && x.is_finite() && !x.is_zero() && !y.is_zero() {
            let args = Arg::new(y).zip(Arg::new(x));
            if let Some(z) = self.quick(args.map(|(y, x)| Op::Polar(y, x)), false) {
                return z;
            }
        }
        // A small ratio in the first quadrant needs its leading zeros on
        // top of the working precision. Smaller ones take the quotient path.
        let gap = if x.neg || !x.is_finite() || !y.is_finite() || x.is_zero() || y.is_zero() {
            0
        } else {
            (x.adjusted() - y.adjusted() + 1).max(0)
        };
        // The rounded quotient t has the direction of atan(t) only if t^2/3 is
        // below the relative distance of an inexact t from a boundary. That
        // distance shrinks with the digits of the operands. Beyond the workspace
        // limit the quotient is still within one unit in the last place.
        let long = y.precision().max(self.p + 1 + x.precision()) as i64;
        let room = MATH_PLACES.saturating_sub(self.p + 32) as i64;
        let decided = 2 * (gap - 2) >= long || gap > room;
        let mut extra = if gap > self.p as i64 + 33 && decided {
            0
        } else {
            gap as usize
        };
        let mut first = true;
        loop {
            let Some(w) = self.math_work(extra) else {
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
                        w.atan_pos(&w.fixed(&ratio))
                    }
                };
                if x.neg { pi - t } else { t }
            };
            let v = w.decimal(&a).with_sign(y.neg);
            if !first {
                let v = self.settle(v);
                return self.approximate(v, false);
            }
            if self.certain(&v) {
                return self.approximate(v, false);
            }
            first = false;
            extra = self.retry(extra, &[y, x]);
        }
    }
}
