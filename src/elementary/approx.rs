//! Elementary functions on finite, nonzero decimal operands using the
//! kernels in `kernel.rs`.
//!
//! Every function returns None when an operand is outside the range of the
//! tables. The rounding steps return None when the interval around an
//! approximation contains a boundary. This includes every exact result, so
//! callers do not need to recognize those first. In both cases the caller
//! continues with the wide workspace.

use super::{
    Trig, arith,
    kernel::{self, Real, some},
};
use crate::{
    Rounding,
    bounded::{Value, Wide, last_digit},
};

/// Finite nonzero magnitude c 10^exp with its sign.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Arg {
    /// Sign of the operand.
    pub(crate) neg: bool,
    /// Coefficient, least significant word first.
    pub(crate) c: [u64; 4],
    /// Decimal exponent.
    pub(crate) exp: i64,
}

/// Sign, coefficient and exponent of a rounded result.
pub(crate) type Rounded = (bool, [u64; 4], i64);

/// Lower and upper end of an interval.
pub(crate) type Ends = (Value, Value);

/// Signed approximation v 10^exp.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Approx<const N: usize> {
    /// Sign of the result.
    neg: bool,
    /// Magnitude with its error bound.
    v: Real<N>,
    /// Decade kept outside the significand.
    exp: i64,
}

/// Exponential family.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Exp {
    /// Natural exponential.
    Natural,
    /// Base two exponential.
    Binary,
    /// Natural exponential minus one.
    MinusOne,
    /// Hyperbolic sine.
    Sinh,
    /// Hyperbolic cosine.
    Cosh,
    /// Hyperbolic tangent.
    Tanh,
}

/// Logarithm family.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Log {
    /// Natural logarithm.
    Natural,
    /// Base two logarithm.
    Binary,
    /// Base ten logarithm.
    Decimal,
    /// Natural logarithm after adding one.
    PlusOne,
}

/// Inverse functions.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Inverse {
    /// Inverse sine.
    Asin,
    /// Inverse cosine.
    Acos,
    /// Inverse tangent.
    Atan,
    /// Inverse hyperbolic sine.
    Asinh,
    /// Inverse hyperbolic cosine.
    Acosh,
    /// Inverse hyperbolic tangent.
    Atanh,
}

/// One elementary function with its operands.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Op {
    /// Exponential family.
    Exp(Exp, Arg),
    /// Logarithm of a positive number, or of 1 + x > 0.
    Log(Log, Arg),
    /// Ratio of the logarithms of two positive numbers.
    LogBase(Arg, Arg),
    /// Power of a positive base, and the sign of the result.
    Pow(bool, Arg, Arg),
    /// Inverse function inside its domain.
    Inverse(Inverse, Arg),
    /// Angle of the point (x, y), given as (y, x).
    Polar(Arg, Arg),
    /// Function of an angle in radians.
    Radians(Trig, Arg),
    /// Function of an angle in half turns.
    HalfTurns(Trig, Arg),
    /// Circle constant.
    #[cfg(feature = "alloc")]
    Pi,
}

impl Op {
    /// Evaluate with N words.
    #[inline(never)]
    pub(crate) const fn eval<const N: usize>(self) -> Option<Approx<N>> {
        match self {
            Self::Exp(op, x) => Approx::exp(x, op),
            Self::Log(op, x) => Approx::log(x, op),
            Self::LogBase(x, b) => Approx::log_base(x, b),
            Self::Pow(neg, x, y) => Approx::pow(neg, x, y),
            Self::Inverse(op, x) => Approx::inverse(x, op),
            Self::Polar(y, x) => Approx::polar(y, x),
            Self::Radians(op, x) => Approx::trig(op, some!(Turns::radians(x))),
            Self::HalfTurns(op, x) => Approx::trig(op, some!(Turns::half_turns(x))),
            #[cfg(feature = "alloc")]
            Self::Pi => Some(Approx::new(false, Approx::pi(), 0)),
        }
    }
}

/// Largest exponent of ten in the integer differences below.
const MAX_PLACES: i64 = 76;

#[cfg(feature = "alloc")]
impl Arg {
    /// Take a finite nonzero number of up to four words.
    pub(crate) fn new(x: &crate::Decimal) -> Option<Self> {
        if !x.is_finite() || x.is_zero() {
            return None;
        }
        let mut c = [0; 4];
        match &x.coeff {
            crate::Small(n) => c = [*n as u64, (*n >> 64) as u64, 0, 0],
            crate::Coeff::Large(_) => {
                if x.precision() > 78 {
                    return None;
                }
                let n = x.coeff.big();
                if n.bits() > 256 {
                    return None;
                }
                for (z, d) in c.iter_mut().zip(n.iter_u64_digits()) {
                    *z = d;
                }
            }
        }
        Some(Self {
            neg: x.neg,
            c,
            exp: x.exp,
        })
    }
}

/// Starting values for Newton's iteration in the high-precision workspace.
#[cfg(feature = "alloc")]
pub(crate) mod seed {
    use super::Real;

    /// Fraction of five words and the exponent of its unit value.
    type Seed = Option<([u64; 5], i64)>;

    /// ln(c 2^e) for an argument of at least one.
    pub(crate) fn ln(c: [u64; 4], e: i64) -> Seed {
        let (neg, z) = Real::<5>::integer(c)?.scale(e).ln(0);
        (!neg).then_some((z.m, z.e))
    }

    /// atan(c 2^e) for a positive argument.
    pub(crate) fn atan(c: [u64; 4], e: i64) -> Seed {
        let z = Real::<5>::integer(c)?.scale(e).atan2(Real::ONE);
        Some((z.m, z.e))
    }
}

impl Arg {
    /// Convert the magnitude to the working precision.
    #[inline(always)]
    const fn real<const N: usize>(self) -> Option<Real<N>> {
        let c = some!(Real::integer(self.c));
        if self.exp == 0 {
            return Some(c);
        }
        Some(c.times(some!(Real::ten(self.exp))))
    }

    /// Exact | |x| - 1 | as an integer in units of 10^exp, and whether
    /// |x| < 1. Only fractional inputs with a representable unit apply.
    const fn offset<const N: usize>(self) -> Option<(Real<N>, bool)> {
        if self.exp < -MAX_PLACES || self.exp > 0 {
            return None;
        }
        let one = power(-self.exp);
        let (d, less) = kernel::sub(self.c, one);
        let d = if less { kernel::sub(one, self.c).0 } else { d };
        if let [0, 0, 0, 0] = d {
            return None;
        }
        Some((some!(Real::integer(d)), less))
    }

    /// | |x| - 1 | with a small relative error.
    const fn gap<const N: usize>(self) -> Option<Real<N>> {
        if let Some((d, _)) = self.offset::<N>() {
            return Some(d.times(some!(Real::ten(self.exp))));
        }
        let (d, _) = some!(self.real::<N>()).combine(Real::ONE, true);
        Some(d)
    }

    /// Signed natural logarithm of the magnitude.
    #[inline(always)]
    const fn ln<const N: usize>(self) -> Option<(bool, Real<N>)> {
        let (neg, v) = some!(Real::<N>::integer(self.c)).ln(self.exp);
        // Near one the integer multiples of ln(2) and ln(10) cancel. The
        // difference from one is an exact integer there.
        if v.e < -19 {
            let (d, less) = some!(self.offset::<N>());
            return Some((less, d.times(some!(Real::ten(self.exp))).ln_1p_small(less)));
        }
        Some((neg, v))
    }
}

/// Power of ten below 10^77 in four words.
const fn power(n: i64) -> [u64; 4] {
    let [a, b, c, d, ..] = crate::bounded::power(n as usize).into_limbs();
    [a, b, c, d]
}

/// Convert natural to decimal logarithms.
#[inline(always)]
const fn log10_e<const N: usize>() -> Real<N> {
    constant(&super::tables::LOG10_E, 0)
}

/// Power of ten to subtract from a number above one. Clamp the exponent
/// where the term falls below the last place, which is above 10^-97.
#[inline(always)]
const fn tiny<const N: usize>(k: i64) -> Option<Real<N>> {
    Real::ten(if k < -100 { -100 } else { k })
}

/// Normalize a table constant times a power of two.
#[inline(always)]
const fn constant<const N: usize>(x: &[u64; 5], e: i64) -> Real<N> {
    Real::table(x, e)
}

impl<const N: usize> Approx<N> {
    /// Attach the sign and decade.
    #[inline(always)]
    const fn new(neg: bool, v: Real<N>, exp: i64) -> Self {
        Self { neg, v, exp }
    }

    /// Exponential functions. |x| below 2^-10 uses a series in x for
    /// functions with a small result.
    #[inline(always)]
    const fn exp(x: Arg, op: Exp) -> Option<Self> {
        let r = some!(x.real::<N>());
        let small = r.e <= -10;
        match op {
            Exp::Natural | Exp::Binary => {
                let c = if matches!(op, Exp::Binary) {
                    constant(&super::tables::LOG10_2, 0)
                } else {
                    log10_e()
                };
                let (m, k) = some!(r.times(c).exp10(x.neg));
                Some(Self::new(false, m, k))
            }
            Exp::MinusOne if small => Some(Self::new(x.neg, r.exp_m1_small(x.neg), 0)),
            Exp::MinusOne => {
                let (m, k) = some!(r.times(log10_e()).exp10(x.neg));
                if x.neg {
                    let z = Real::ONE.minus(m.times(some!(Real::ten(k))));
                    return Some(Self::new(true, z, 0));
                }
                Some(Self::new(false, m.minus(some!(tiny(-k))), k))
            }
            Exp::Sinh if small => Some(Self::new(x.neg, r.sin_small::<true>(), 0)),
            Exp::Tanh if small => {
                let z = r.sin_small::<true>().over(r.cosh_small());
                Some(Self::new(x.neg, z, 0))
            }
            Exp::Sinh | Exp::Cosh | Exp::Tanh => {
                let (m, k) = some!(r.times(log10_e()).exp10(false));
                let inv = m.recip().times(some!(tiny(-2 * k)));
                Some(match op {
                    Exp::Sinh => Self::new(x.neg, m.minus(inv).scale(-1), k),
                    Exp::Cosh => Self::new(false, m.plus(inv).scale(-1), k),
                    _ => Self::new(x.neg, m.minus(inv).over(m.plus(inv)), 0),
                })
            }
        }
    }

    /// Logarithms of a positive operand, or of 1 + x > 0.
    #[inline(always)]
    const fn log(x: Arg, op: Log) -> Option<Self> {
        let (neg, v) = if matches!(op, Log::PlusOne) {
            some!(Self::ln_1p(x))
        } else {
            some!(x.ln())
        };
        let v = match op {
            Log::Natural | Log::PlusOne => v,
            Log::Decimal => v.times(log10_e()),
            Log::Binary => v.times(constant(&super::tables::LOG2_E_2, 1)),
        };
        Some(Self::new(neg, v, 0))
    }

    /// Keep the exact difference 1 - |x| for negative arguments.
    const fn ln_1p(x: Arg) -> Option<(bool, Real<N>)> {
        if let Some(r) = x.real::<N>() {
            if r.e <= -20 {
                return Some((x.neg, r.ln_1p_small(x.neg)));
            }
            if !x.neg {
                return Some(r.plus(Real::ONE).ln(0));
            }
        } else if x.exp > 0 && !x.neg {
            // 1/x < 10^-160 is below the resolution of ln(x).
            return x.ln();
        }
        // A positive operand can also exceed the word count. Only negative
        // ones become a difference.
        let (d, less) = some!(x.offset::<N>());
        if !x.neg || !less {
            return None;
        }
        Some(d.ln(x.exp))
    }

    /// Inverse trigonometric and hyperbolic functions inside their domain.
    #[inline(always)]
    const fn inverse(x: Arg, op: Inverse) -> Option<Self> {
        let r = some!(x.real::<N>());
        let v = match op {
            Inverse::Atan => r.atan2(Real::ONE),
            Inverse::Asin => r.atan2(some!(Self::leg(x, r))),
            Inverse::Acos => {
                let v = some!(Self::leg(x, r)).atan2(r);
                let v = if x.neg { Self::pi().minus(v) } else { v };
                return Some(Self::new(false, v, 0));
            }
            Inverse::Atanh if r.e <= -10 => r.atan_small::<true>(),
            Inverse::Atanh => {
                let (_, v) = r.plus(Real::ONE).over(some!(x.gap())).ln(0);
                v.scale(-1)
            }
            Inverse::Asinh => {
                let root = r.times(r).plus(Real::ONE).sqrt();
                Self::area(r, root)
            }
            Inverse::Acosh => {
                let root = some!(Self::leg(x, r));
                Self::area(root, r)
            }
        };
        Some(Self::new(x.neg, v, 0))
    }

    /// sqrt(|1 - x²|) from the factored difference, for r = |x|.
    #[inline(always)]
    const fn leg(x: Arg, r: Real<N>) -> Option<Real<N>> {
        Some(some!(x.gap::<N>()).times(r.plus(Real::ONE)).sqrt())
    }

    /// Hyperbolic angle with the given sine and cosine.
    #[inline(always)]
    const fn area(sinh: Real<N>, cosh: Real<N>) -> Real<N> {
        if sinh.e <= -11 {
            return sinh.over(cosh).atan_small::<true>();
        }
        sinh.plus(cosh).ln(0).1
    }

    /// Circle constant.
    #[inline(always)]
    const fn pi() -> Real<N> {
        constant(&super::tables::PI_4, 2)
    }

    /// Polar angle of (x, y) for finite nonzero operands.
    #[inline(always)]
    const fn polar(y: Arg, x: Arg) -> Option<Self> {
        let shift = if y.exp > x.exp { y.exp } else { x.exp };
        let a = Arg {
            exp: y.exp - shift,
            ..y
        };
        let b = Arg {
            exp: x.exp - shift,
            ..x
        };
        let v = some!(a.real::<N>()).atan2(some!(b.real()));
        let v = if x.neg { Self::pi().minus(v) } else { v };
        Some(Self::new(y.neg, v, 0))
    }

    /// Positive base raised to a power. The caller supplies the sign.
    #[inline(always)]
    const fn pow(neg: bool, x: Arg, y: Arg) -> Option<Self> {
        let (sign, v) = some!(x.ln::<N>());
        let t = v.times(log10_e()).times(some!(y.real()));
        let (m, k) = some!(t.exp10(sign ^ y.neg));
        Some(Self::new(neg, m, k))
    }

    /// Ratio of two logarithms.
    const fn log_base(x: Arg, base: Arg) -> Option<Self> {
        let (a, u) = some!(x.ln::<N>());
        let (b, v) = some!(base.ln::<N>());
        Some(Self::new(a ^ b, u.over(v), 0))
    }

    /// Sine, cosine or tangent of an angle given in turns.
    ///
    /// The angle is quadrant π/2 ± rho π/2 for 0 < rho <= 1/2.
    #[inline(always)]
    const fn trig(op: Trig, x: Turns<N>) -> Option<Self> {
        let (s, c) = x.pair();
        Some(match op {
            Trig::Sin => s,
            Trig::Cos => c,
            Trig::Tan => Self::new(s.neg ^ c.neg, s.v.over(c.v), 0),
        })
    }
}

/// Angle reduced to a quadrant and a signed distance from its axis.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Turns<const N: usize> {
    /// Sign of the original argument.
    neg: bool,
    /// Nearest multiple of a quarter turn, modulo four.
    quadrant: u8,
    /// The argument lies below that multiple.
    before: bool,
    /// Distance in radians, at most pi/4.
    a: Real<N>,
}

impl<const N: usize> Turns<N> {
    /// Build the angle from |x| = (q ± rho) quarter turns.
    #[inline(always)]
    const fn new(neg: bool, quadrant: u8, before: bool, rho: Real<N>) -> Self {
        Self {
            neg,
            quadrant: quadrant & 3,
            before,
            a: rho.times(Approx::pi()).scale(-1),
        }
    }

    /// Reduce an argument in radians below 2^24.
    #[inline(always)]
    pub(crate) const fn radians(x: Arg) -> Option<Self> {
        let r = some!(x.real::<N>());
        if r.e < 0 {
            return Some(Self {
                neg: x.neg,
                quadrant: 0,
                before: false,
                a: r,
            });
        }
        // 2/pi
        let t = r.times(constant(&super::tables::INV_PI, 1));
        let (q, before, rho) = some!(t.nearest());
        Some(Self::new(x.neg, q, before, rho))
    }

    /// Reduce x half turns exactly. The remainder modulo two is an integer
    /// in units of 10^exp.
    #[inline(always)]
    pub(crate) const fn half_turns(x: Arg) -> Option<Self> {
        if x.exp < -75 || x.exp >= 0 {
            return None;
        }
        let unit = power(-x.exp);
        // Twice the argument counts quarter turns.
        let (twice, carry) = kernel::add(x.c, x.c);
        if carry {
            return None;
        }
        let (n, r) = if kernel::sub(twice, unit).1 {
            (0, twice)
        } else {
            use ruint::aliases::U256;
            let (n, r) = arith::div_rem(
                arith::extend(U256::from_limbs(twice)),
                arith::extend(U256::from_limbs(unit)),
            );
            let [a, b, c, d, ..] = r.into_limbs();
            (n.as_limbs()[0] as u8, [a, b, c, d])
        };
        let rest = kernel::sub(unit, r).0;
        let before = kernel::sub(rest, r).1;
        let r = if before { rest } else { r };
        if let [0, 0, 0, 0] = r {
            return None;
        }
        let rho = some!(Real::integer(r)).times(some!(Real::ten(x.exp)));
        Some(Self::new(x.neg, n.wrapping_add(before as u8), before, rho))
    }

    /// Requested components, sharing one table lookup and square.
    #[inline(always)]
    pub(crate) const fn pair(self) -> (Approx<N>, Approx<N>) {
        // Near an axis the small component needs a relative error bound.
        // The other one then comes from the same reduction.
        let (s, c) = if self.a.e <= -10 {
            (self.a.sin_small::<false>(), self.a.cos_small())
        } else {
            self.a.sin_cos()
        };
        let swap = self.quadrant & 1 != 0;
        let (s, c) = if swap { (c, s) } else { (s, c) };
        let q = self.quadrant;
        let sn = self.neg ^ (q >= 2) ^ (!swap && self.before);
        let cn = (q == 1 || q == 2) ^ (swap && self.before);
        (Approx::new(sn, s, 0), Approx::new(cn, c, 0))
    }
}

/// Sine and cosine of an angle, rounded separately after one reduction.
#[cfg(feature = "alloc")]
#[inline(never)]
pub(crate) fn angle<const N: usize>(
    x: Arg,
    p: usize,
    mode: Rounding,
) -> Option<(Rounded, Rounded)> {
    let (s, c) = Turns::<N>::radians(x)?.pair();
    Some((s.round(p, mode)?, c.round(p, mode)?))
}

/// Intervals around the sine and cosine of an angle after one reduction.
#[inline(never)]
pub(crate) const fn angle_intervals<const N: usize>(x: Arg) -> Option<(Ends, Ends)> {
    let (s, c) = some!(Turns::<N>::radians(x)).pair();
    Some((some!(s.interval()), some!(c.interval())))
}

impl<const N: usize> Approx<N> {
    /// Round to p digits if the interval has a single answer. The result
    /// is always inexact, since intervals around p-digit values fail.
    #[inline(never)]
    pub(crate) const fn round(self, p: usize, mode: Rounding) -> Option<Rounded> {
        let d = some!(self.v.digits(p as i64));
        let err = d.err;
        // Reject a neighborhood of both integers and of the midpoint.
        if d.frac <= err || d.frac >= u64::MAX - err || d.frac.abs_diff(1 << 63) <= err {
            return None;
        }
        let mut c = kernel::words(d.int);
        let mut exp = d.exp + self.exp;
        // The midpoint itself was rejected above.
        let half = if d.frac < 1 << 63 {
            core::cmp::Ordering::Less
        } else {
            core::cmp::Ordering::Greater
        };
        let last = if matches!(mode, Rounding::ZeroFiveUp) {
            let [a, b, x, y] = c;
            last_digit(Wide::from_limbs([a, b, x, y, 0, 0, 0, 0]))
        } else {
            0
        };
        if mode.increment(self.neg, last, half) {
            c = kernel::add(c, [1, 0, 0, 0]).0;
            // Only the next power of ten gains a digit.
            if !kernel::sub(c, power(p as i64)).1 {
                c = power(p as i64 - 1);
                exp += 1;
            }
        }
        Some((self.neg, c, exp))
    }

    /// Endpoints with as many digits as the precision supports.
    #[inline(never)]
    pub(crate) const fn interval(self) -> Option<(Value, Value)> {
        let (int, err, exp) = some!(self.v.scaled());
        let m = kernel::words(int);
        let err = [err, 0, 0, 0, 0, 0, 0, 0];
        let (lo, below) = kernel::sub(m, err);
        if below {
            return None;
        }
        let exp = exp + self.exp;
        Some((
            Value {
                tail: true,
                ..Value::new(self.neg, Wide::from_limbs(lo), exp)
            },
            Value {
                tail: true,
                ..Value::new(self.neg, Wide::from_limbs(kernel::add(m, err).0), exp)
            },
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::{Approx, Arg, Exp, Inverse, Log, Turns};
    use crate::{
        Kind,
        bounded::Value,
        elementary::{self, Input, Output, Trig},
        interchange::Fields,
    };

    /// Check that the claimed interval holds the 128-place result, and
    /// that the bound is useful. Return whether it applied at all.
    fn check<const N: usize>(name: &str, x: Arg, z: Option<Approx<N>>, wide: Output) -> bool {
        let Some((lo, hi)) = z.and_then(Approx::interval) else {
            return false;
        };
        let Output::Finite(want) = wide else {
            panic!("{name}({x:?}) has no finite reference");
        };
        let below = |a: Value, b: Value| {
            let gap = a.sum(Value { neg: !b.neg, ..b }, false);
            gap.m.is_zero() || gap.neg
        };
        // Either side may hold more digits. Widen both by one unit in the
        // last place, which also covers the error of the reference.
        let widen = |v: Value, up: bool| Value {
            m: if up == v.neg {
                v.m - crate::bounded::Wide::ONE
            } else {
                v.m + crate::bounded::Wide::ONE
            },
            ..v
        };
        let (a, b) = if want.neg { (hi, lo) } else { (lo, hi) };
        assert!(
            below(widen(a, false), widen(want, true)) && below(widen(want, false), widen(b, true)),
            "{N} words: {name}({x:?}) = {z:?}, want {want:?}, interval {lo:?} {hi:?}"
        );
        true
    }

    /// Small deterministic generator.
    struct Rng(u64);
    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }
        fn arg(&mut self, digits: u32, low: i64, high: i64) -> Arg {
            let n = 1 + self.next() % u64::from(digits);
            let mut c = ruint::aliases::U256::ZERO;
            for i in 0..n {
                let d = if i == 0 {
                    1 + self.next() % 9
                } else {
                    self.next() % 10
                };
                c = c * ruint::aliases::U256::from(10) + ruint::aliases::U256::from(d);
            }
            let order = low + (self.next() % (high - low + 1) as u64) as i64;
            Arg {
                neg: self.next().is_multiple_of(2),
                c: c.into_limbs(),
                exp: order + 1 - n as i64,
            }
        }
    }

    fn input(x: Arg) -> Input {
        Fields {
            neg: x.neg,
            kind: Kind::Finite,
            coeff: ruint::aliases::U256::from_limbs(x.c),
            exp: x.exp,
        }
        .into()
    }

    fn run<const N: usize>(digits: u32) {
        let mut rng = Rng(0x1234_5678_9abc_def1 + N as u64);
        let mut counts = [(0, 0); 24];
        for _ in 0..if cfg!(debug_assertions) { 400 } else { 20_000 } {
            let mut slots = counts.iter_mut();
            let mut check = |name: &str, x, z: Option<Approx<N>>, w| {
                let (tried, used) = slots.next().unwrap();
                *tried += 1;
                *used += u32::from(check(name, x, z, w));
            };
            let x = rng.arg(digits, -6, 2);
            let pos = Arg { neg: false, ..x };
            let i = input(x);
            check("exp", x, Approx::exp(x, Exp::Natural), elementary::exp(i));
            check(
                "exp_m1",
                x,
                Approx::exp(x, Exp::MinusOne),
                elementary::exp_m1(i),
            );
            // The reference drops the smaller exponential beyond 92.
            let h = rng.arg(digits, -6, 0);
            check(
                "sinh",
                h,
                Approx::exp(h, Exp::Sinh),
                elementary::sinh(input(h)),
            );
            check(
                "cosh",
                h,
                Approx::exp(h, Exp::Cosh),
                elementary::cosh(input(h)),
            );
            let unit = rng.arg(digits, -6, 0);
            check(
                "tanh",
                unit,
                Approx::exp(unit, Exp::Tanh),
                elementary::tanh(input(unit)),
            );
            let p = input(pos);
            check("ln", pos, Approx::log(pos, Log::Natural), elementary::ln(p));
            check(
                "log2",
                pos,
                Approx::log(pos, Log::Binary),
                elementary::log2(p),
            );
            check(
                "log10",
                pos,
                Approx::log(pos, Log::Decimal),
                elementary::log10(p),
            );
            check(
                "ln_1p",
                pos,
                Approx::log(pos, Log::PlusOne),
                elementary::ln_1p(p),
            );
            check(
                "atan",
                x,
                Approx::inverse(x, Inverse::Atan),
                elementary::atan(i),
            );
            check(
                "asinh",
                x,
                Approx::inverse(x, Inverse::Asinh),
                elementary::asinh(i),
            );
            let u = rng.arg(digits, -6, -1);
            let v = input(u);
            check(
                "ln_1p",
                u,
                Approx::log(u, Log::PlusOne),
                elementary::ln_1p(v),
            );
            check(
                "asin",
                u,
                Approx::inverse(u, Inverse::Asin),
                elementary::asin(v),
            );
            check(
                "acos",
                u,
                Approx::inverse(u, Inverse::Acos),
                elementary::acos(v),
            );
            check(
                "atanh",
                u,
                Approx::inverse(u, Inverse::Atanh),
                elementary::atanh(v),
            );
            for op in [Trig::Sin, Trig::Cos, Trig::Tan] {
                let z = Turns::radians(x).and_then(|t| Approx::trig(op, t));
                check("trig", x, z, elementary::trig(op, i));
            }
            let y = rng.arg(digits, -3, 1);
            check(
                "atan2",
                y,
                Approx::polar(y, x),
                elementary::atan2(input(y), i),
            );
            check(
                "pow",
                pos,
                Approx::pow(false, pos, y),
                elementary::pow(p, input(y)),
            );
        }
        for (i, (t, u)) in counts.into_iter().enumerate() {
            assert!(u * 10 >= t * 9, "{N} words: function {i} applied {u}/{t}");
        }
    }

    #[test]
    fn two_words_enclose() {
        run::<2>(16);
    }

    #[test]
    fn three_words_enclose() {
        run::<3>(34);
    }

    #[test]
    fn five_words_enclose() {
        run::<5>(70);
    }
}
