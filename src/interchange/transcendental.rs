//! Rounding decisions for IEEE elementary functions.
//!
//! Keep the error in units of the workspace (10^-128). Both endpoints
//! must give the same representation and range conditions. A narrow
//! interval alone says nothing about its position relative to a midpoint.

use core::marker::PhantomData;

use ruint::aliases::U1024 as Int;

use super::{
    Bits256, Fields as Word,
    finish::{Rounded, Unrounded, round, round_value, value},
    kernel::Layout,
};
use crate::{
    Kind, Rounding, Status,
    bounded::{Value, Wide},
    elementary::{
        self, Offset, Trig,
        approx::{Approx, Arg, Exp, Inverse, Log, Op, Turns},
        arith::{div_rem, extend, isqrt, lt, narrow, power, product, quotient, word},
        constants::{LN2, LN10, ONE, PI},
        kernel::some,
        small::{self, Even},
        ten,
    },
    limbs::{add, digits, mul_low, sub},
    traits::number::radians,
};

/// One operation's result and conditions, before choosing BID or DPD.
type Answer = (Word, Status);

/// Only decimal256 can exceed the table. Round each component separately
/// so that an ambiguous component cannot contaminate its partner's status.
#[cfg(feature = "alloc")]
fn large_answer(pair: &crate::math::Reduced, op: Trig, r: Rounding) -> Answer {
    let mut ctx = crate::Context::DECIMAL256.with_rounding(r);
    let value = pair.round(&mut ctx, op);
    Word::from_rounded(&value).map_or(UNCERTAIN, |v| (v, ctx.status()))
}

/// The 160-digit window also admits 35 to 39 digit coefficients.
/// For these, 2*pi * 2^128 * 10^-32 < 22 million workspace units.
/// Wider inputs use 210 digits, leaving at least 140 after multiplication.
const fn trig_error(x: Word) -> Int {
    let n = x.coeff.bit_len();
    word(if n >= 113 && n <= 128 { 1 << 25 } else { 4096 })
}

/// Exact integer of magnitude at most 6144, or a signed zero.
const fn integer(neg: bool, n: u128) -> Answer {
    (Word::finite(neg, n, 0), Status::EMPTY)
}

/// Infinite limit, with a condition only at a pole.
const fn infinity(neg: bool, flags: Status) -> Answer {
    (Word::special(neg, Kind::Infinite), flags)
}

/// Reject a domain error without inventing diagnostic digits.
const INVALID: Answer = (Word::special(false, Kind::Quiet), Status::INVALID_OPERATION);

/// Rounding was undecidable with the available fixed-size workspace.
const UNCERTAIN: Answer = (
    Word::special(false, Kind::Quiet),
    Status::INSUFFICIENT_STORAGE,
);

/// Preserve sign and payload while quieting signaling NaNs.
const fn quiet(x: Word) -> Answer {
    let flags = if matches!(x.kind, Kind::Signaling) {
        Status::INVALID_OPERATION
    } else {
        Status::EMPTY
    };
    (
        Word {
            kind: Kind::Quiet,
            ..x
        },
        flags,
    )
}

/// Most significant exponent of a nonzero finite word.
const fn order(x: Word) -> i64 {
    x.wide().adjusted()
}

/// A closed interval of nonnegative magnitudes. One unit is 10^-128.
/// Products use at most 300 decimal digits, including the scale factors.
#[derive(Clone, Copy, Debug)]
struct Bounds {
    /// Lower endpoint, rounded toward zero.
    lo: Int,
    /// Upper endpoint, rounded away from zero.
    hi: Int,
}

/// Round an unsigned ratio upward without adding to the numerator.
const fn ceil(a: Int, b: Int) -> Int {
    let (q, r) = div_rem(a, b);
    q.wrapping_add(word(!r.const_is_zero() as u64))
}

impl Bounds {
    /// A value exactly representable in the workspace.
    const fn exact(n: Int) -> Self {
        Self { lo: n, hi: n }
    }

    /// Enclose a positive real constant stored by truncation.
    const fn constant(n: Int) -> Self {
        Self {
            lo: n,
            hi: n.wrapping_add(Int::ONE),
        }
    }

    /// Convert a nonnegative decimal, optionally shifting the decade.
    const fn decimal(x: Word, shift: i64) -> Self {
        Self::exact(extend(x.coeff)).shift(128 + x.exp + shift)
    }

    /// Move the decimal point, rounding each endpoint outward.
    const fn shift(self, n: i64) -> Self {
        if n >= 0 {
            let m = ten(n);
            Self {
                lo: product(self.lo, m),
                hi: product(self.hi, m),
            }
        } else if n < -200 {
            // Even the largest significand used here has fewer than 200 digits.
            Self {
                lo: Int::ZERO,
                hi: word(!self.hi.const_is_zero() as u64),
            }
        } else {
            self.divide(ten(-n))
        }
    }

    /// Divide by an exact positive integer.
    const fn divide(self, n: Int) -> Self {
        Self {
            lo: quotient(self.lo, n),
            hi: ceil(self.hi, n),
        }
    }

    /// Add two positive intervals.
    const fn plus(self, other: Self) -> Self {
        Self {
            lo: self.lo.wrapping_add(other.lo),
            hi: self.hi.wrapping_add(other.hi),
        }
    }

    /// Subtract where the mathematical difference is known to be nonnegative.
    const fn minus(self, other: Self) -> Self {
        Self {
            lo: self.lo.saturating_sub(other.hi),
            hi: self.hi.saturating_sub(other.lo),
        }
    }

    /// Multiply and restore the scale.
    const fn times(self, other: Self) -> Self {
        Self {
            lo: elementary::arith::rescale(product(self.lo, other.lo)),
            hi: ceil(product(self.hi, other.hi), ONE),
        }
    }

    /// Divide by an interval with strictly positive lower endpoint.
    const fn ratio(self, other: Self) -> Self {
        Self {
            lo: quotient(product(self.lo, ONE), other.hi),
            hi: ceil(product(self.hi, ONE), other.lo),
        }
    }

    /// Positive square root. Adding one workspace unit covers a non-square.
    const fn sqrt(self) -> Self {
        Self {
            lo: isqrt(product(self.lo, ONE)),
            hi: isqrt(product(self.hi, ONE)).wrapping_add(Int::ONE),
        }
    }

    /// Enclose an approximation with an absolute error in workspace units.
    const fn around(v: Int, error: Int) -> Self {
        Self {
            lo: v.saturating_sub(error),
            hi: v.wrapping_add(error),
        }
    }

    /// ln(m) for 1 <= m <= 100. After at most six halvings the odd
    /// series uses t <= 1/3. The error in t is below 3 units, that
    /// in t² below 3. Each power step contracts by 1/9 and adds
    /// <2 units. Fewer than 150 terms survive, each costing <9 units
    /// including division. The omitted tail is <10 units. Allow
    /// 4096 units including the six truncated multiples of ln(2).
    const fn ln(self) -> Self {
        let lo = elementary::log_mantissa(self.lo);
        // For m >= 1 the derivative is at most one.
        Self {
            lo,
            hi: lo
                .wrapping_add(self.hi.wrapping_sub(self.lo))
                .wrapping_add(word(4096)),
        }
    }

    /// exp(x) = m * 10^e for 0 <= x <= 6,000,000. Reduction by truncated
    /// ln(10) costs <2,700,000 units. After division by 256 the argument
    /// is <0.01. Each Taylor step contracts the previous term error
    /// by at least 100 and adds <2 units. Fewer than 65 terms survive.
    /// Even allowing 256 units before squaring and a factor of 7 at
    /// each of eight squarings (the last input is <3.17), 10^11 units
    /// cover all errors, including the reduction. Bound the effect of
    /// the input width separately by the derivative of the significand.
    const fn exp(self) -> (Self, i64) {
        let (m, e) = elementary::exp_parts(self.lo);
        let error =
            word(100_000_000_000).wrapping_add(product(self.hi.wrapping_sub(self.lo), word(11)));
        (Self::around(m, error), e)
    }
}

/// Enclose |x| * factor, normalized to one leading digit on the fine
/// scale. The factor has the common series error and the exact
/// significand is below ten.
const fn fine(x: Word, factor: Int) -> Bounds {
    let m = small::mul(small::significand(x.wide().m), factor);
    Bounds::around(m, word(10 * small::ERROR + 1))
}

/// Square on the fine scale. Truncating x first costs <1 unit since
/// |x| < 10^-16, within the allowance for the series.
const fn fine_square(x: Word) -> Int {
    let a = small::fixed(x.wide().m, x.exp);
    small::mul(a, a)
}

/// Extend with zeros, or drop high limbs that are zero.
#[inline(always)]
#[expect(
    clippy::indexing_slicing,
    reason = "the index stays below both limb counts"
)]
const fn resize<const M: usize, const N: usize>(a: [u64; M]) -> [u64; N] {
    let (mut z, mut i) = ([0; N], 0);
    while i < M && i < N {
        z[i] = a[i];
        i += 1;
    }
    z
}

/// Exact one at the workspace scale.
const UNIT: Bounds = Bounds::exact(ONE);

impl Word {
    /// Fields of a rounded number of at most four limbs.
    #[inline(always)]
    const fn from_limbs<const N: usize>(x: Rounded<N>) -> Self {
        if x.infinite {
            return Self::special(x.neg, Kind::Infinite);
        }
        Self::new(x.neg, Bits256::from_limbs(resize(x.coeff)), x.e)
    }

    /// Operand of the fast kernels, for a finite nonzero number.
    #[inline(always)]
    const fn arg(self) -> Arg {
        let x = self;
        Arg {
            neg: x.neg,
            c: x.coeff.into_limbs(),
            exp: x.exp,
        }
    }
}

/// Equal representations of two numbers with the same sign.
const fn same(a: Word, b: Word) -> bool {
    a.kind as u8 == b.kind as u8 && a.coeff.const_eq(&b.coeff) && a.exp == b.exp
}

/// Finite and nonzero.
#[inline(always)]
const fn regular(x: Word) -> bool {
    matches!(x.kind, Kind::Finite) && !x.coeff.const_is_zero()
}

/// The elementary functions of one layout.
///
/// Each layout has its own copy, so that a program links the code and the
/// tables of the formats that it uses.
#[derive(Debug)]
pub(super) struct Math<T, const N: usize>(PhantomData<T>);

impl<T, const N: usize> Clone for Math<T, N> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, const N: usize> Copy for Math<T, N> {}

impl<T: Layout<N>, const N: usize> Math<T, N> {
    /// The functions of T.
    pub(super) const NEW: Self = Self(PhantomData);

    /// Round once to the precision and the exponent range.
    ///
    /// A value with a tail has more digits than the precision.
    const fn round(self, v: &Value, r: Rounding) -> Answer {
        let (x, flags) = round_value::<T, N>(v, r);
        (Word::from_limbs(x), flags)
    }

    /// Evaluate in the narrowest kernel for the precision and round once.
    /// None selects the interval evaluation below, which also handles
    /// exact results and the ends of the exponent range.
    #[inline(never)]
    pub(super) const fn attempt(self, op: Op, r: Rounding) -> Option<Answer> {
        match T::P {
            ..=16 => self.settle(some!(op.eval::<2>()), r),
            17..=34 => self.settle(some!(op.eval::<3>()), r),
            _ => self.settle(some!(op.eval::<5>()), r),
        }
    }

    /// Round one approximation.
    #[inline(always)]
    const fn settle<const W: usize>(self, z: Approx<W>, r: Rounding) -> Option<Answer> {
        let v = some!(z.round(T::P, r));
        if let Some(v) = self.accept(v) {
            return Some(v);
        }
        self.outside(some!(z.interval()), r)
    }

    /// Round both ends of an interval that reaches beyond the normal range.
    /// Truncation must agree as well, which excludes exact results.
    #[cold]
    const fn outside(self, (lo, hi): (Value, Value), r: Rounding) -> Option<Answer> {
        let (a, _) = self.round(&lo, Rounding::Down);
        let (b, _) = self.round(&hi, Rounding::Down);
        if !same(a, b) {
            return None;
        }
        let answer = self.agree(lo, hi, r);
        if answer.1.contains(Status::INSUFFICIENT_STORAGE) {
            return None;
        }
        Some(answer)
    }

    /// Sine and cosine from one reduction and one table lookup.
    #[inline(never)]
    const fn attempt_pair(self, x: Arg, r: Rounding) -> Option<(Answer, Answer)> {
        match T::P {
            ..=16 => self.components::<2>(x, r),
            17..=34 => self.components::<3>(x, r),
            _ => self.components::<5>(x, r),
        }
    }

    /// Round both components of one reduced angle.
    #[inline(always)]
    const fn components<const W: usize>(self, x: Arg, r: Rounding) -> Option<(Answer, Answer)> {
        let (s, c) = some!(Turns::<W>::radians(x)).pair();
        Some((
            some!(self.accept(some!(s.round(T::P, r)))),
            some!(self.accept(some!(c.round(T::P, r)))),
        ))
    }

    /// Accept a full-precision result in the normal range. The interval
    /// path raises the range conditions for everything else. That includes
    /// the lowest normal decade, because a tiny value can round up into it.
    #[inline(always)]
    const fn accept(self, (neg, c, exp): (bool, [u64; 4], i64)) -> Option<Answer> {
        if exp <= -T::BIAS || exp > T::TOP - T::BIAS {
            return None;
        }
        let x = Word::new(neg, Bits256::from_limbs(c), exp);
        Some((x, Status(Status::INEXACT.0 | Status::ROUNDED.0)))
    }

    /// Round an inexact result. Its endpoints need not themselves be
    /// inexact. Check tininess before rounding and never infer exactness
    /// from a truncated series that happens to end in zeros.
    const fn decide(self, neg: bool, v: Bounds, e: i64, r: Rounding) -> Answer {
        if v.lo.const_is_zero() || v.hi.bit_len() > 512 {
            return UNCERTAIN;
        }
        self.agree(
            Value::new(neg, narrow(v.lo), e - 128),
            Value::new(neg, narrow(v.hi), e - 128),
            r,
        )
    }

    /// Require one representation and one set of range conditions.
    const fn agree(self, lo: Value, hi: Value, r: Rounding) -> Answer {
        let (a, f) = self.round(&lo, r);
        let (b, g) = self.round(&hi, r);
        let range = Status::OVERFLOW.0 | Status::SUBNORMAL.0 | Status::CLAMPED.0;
        if !same(a, b) || f.0 & range != g.0 & range {
            return UNCERTAIN;
        }
        let mut flags = Status(f.0 | Status::INEXACT.0 | Status::ROUNDED.0);
        if flags.contains(Status::SUBNORMAL) {
            flags.0 |= Status::UNDERFLOW.0;
        }
        (a, flags)
    }

    /// Round x * factor for a factor close to one on the fine scale.
    /// The exact significand is below ten, so the bound grows by ten.
    /// Relative precision resolves rational corrections down to 10^-147.
    const fn small(self, x: Word, factor: Int, r: Rounding) -> Answer {
        self.decide(x.neg, fine(x, factor), order(x) - small::EXTRA, r)
    }

    /// Round an odd function of a small operand.
    const fn small_odd(self, x: Word, f: Even, r: Rounding) -> Answer {
        self.small(x, f.at(fine_square(x)), r)
    }

    /// Round 1 + d or 1 - d on the fine scale. The operand itself is exact
    /// here, so the first omitted power decides every direct tie.
    const fn beside_one(self, d: Int, larger: bool, r: Rounding) -> Answer {
        let one = small::one();
        let v = if larger {
            one.wrapping_add(d)
        } else {
            one.wrapping_sub(d)
        };
        self.decide(
            false,
            Bounds::around(v, word(small::ERROR)),
            -small::EXTRA,
            r,
        )
    }

    /// Round a small angle's sine or tangent, or the reciprocal tangent.
    const fn axis(self, neg: bool, offset: Offset, f: Even, inverse: bool, r: Rounding) -> Answer {
        let v = Bounds::around(offset.odd(f), offset.error.wrapping_add(word(4)));
        if inverse {
            self.decide(neg, UNIT.ratio(v), -offset.k, r)
        } else {
            self.decide(neg, v, offset.k, r)
        }
    }

    /// The true magnitude is strictly on one side of a representable
    /// anchor and closer than half the smaller adjacent spacing. Place
    /// a witness two digits below full precision on that side. This
    /// also handles powers of ten, directed rounding and tiny results.
    const fn beside(self, x: Word, larger: bool, r: Rounding) -> Answer {
        // At most P + 2 digits, which N limbs always hold.
        let m = resize(x.coeff.into_limbs());
        let k = T::P + 2 - digits((m, [0; N]), T::TEN);
        #[expect(clippy::indexing_slicing, reason = "k is at most P + 1")]
        let m = mul_low(m, T::TEN[k].0);
        let m = if larger {
            add(m, [0; N], true).0
        } else {
            sub(m, [0; N], true).0
        };
        let v = Unrounded {
            neg: x.neg,
            m: (m, [0; N]),
            e: x.exp - k as i64,
            tail: false,
        };
        let (x, flags) = round::<T, T, N, N>(v, r);
        (Word::from_limbs(x), flags)
    }
}

/// Split an exact logarithm into a significand and a signed decade.
const fn logarithm(m: Bounds, e: i64) -> (bool, Bounds) {
    let decades = word(e.unsigned_abs());
    let a = Bounds {
        lo: product(decades, LN10),
        hi: product(decades, LN10.wrapping_add(Int::ONE)),
    };
    let b = m.ln();
    if e < 0 {
        (true, a.minus(b))
    } else {
        (false, a.plus(b))
    }
}

impl<T: Layout<N>, const N: usize> Math<T, N> {
    /// Exact representable powers, poles and near-one arguments must
    /// be handled before the first interval division.
    const fn log(self, x: Word, op: Log, r: Rounding) -> Answer {
        if regular(x)
            && (!x.neg || matches!(op, Log::PlusOne))
            && let Some(answer) = self.attempt(Op::Log(op, x.arg()), r)
        {
            return answer;
        }
        if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
            return quiet(x);
        }
        if matches!(x.kind, Kind::Infinite) {
            return if x.neg {
                INVALID
            } else {
                infinity(false, Status::EMPTY)
            };
        }
        if x.coeff.const_is_zero() {
            return if matches!(op, Log::PlusOne) {
                (x, Status::EMPTY)
            } else {
                infinity(true, Status::DIVISION_BY_ZERO)
            };
        }
        let e = order(x);
        let one = Word::finite(false, 1, 0);
        if matches!(op, Log::PlusOne) {
            if x.neg {
                match x.magnitude(one) {
                    core::cmp::Ordering::Greater => return INVALID,
                    core::cmp::Ordering::Equal => return infinity(true, Status::DIVISION_BY_ZERO),
                    core::cmp::Ordering::Less => {}
                }
            }
            if e < -(T::P as i64 + 2) {
                // ln(1+x) < x and the relative error is below 2|x|.
                return self.beside(x, x.neg, r);
            }
            if e < -16 {
                let a = small::fixed(x.wide().m, x.exp);
                return self.small(x, small::growth(a, x.neg, true), r);
            }
            if e < 0 {
                let a = Bounds::decimal(x, 0);
                let v = if x.neg {
                    // Near -1, normalize the exact difference before the
                    // logarithm instead of taking a huge reciprocal.
                    let mut m = UNIT.minus(a);
                    let mut k = 0;
                    while lt(m.lo, ONE) {
                        m = m.shift(1);
                        k -= 1;
                    }
                    logarithm(m, k).1
                } else {
                    UNIT.plus(a).ln()
                };
                return self.decide(x.neg, v, 0, r);
            }
        } else {
            if x.neg {
                return INVALID;
            }
            if x.wide().m.const_eq(&crate::bounded::scale_256(
                Wide::ONE,
                (x.precision() - 1) as u32,
            )) && (matches!(op, Log::Decimal) || e == 0)
            {
                return integer(e < 0, e.unsigned_abs() as u128);
            }
            if matches!(op, Log::Binary)
                && let Some(k) = elementary::binary_power(x.wide().m, x.exp)
            {
                return integer(k < 0, k.unsigned_abs() as u128);
            }
            // Keep relative precision when the logarithm is itself small.
            if let Some((below, d)) = small::near_one(x.wide().m, x.exp) {
                let [a, b, c, d, ..] = d.into_limbs();
                let d = Word::new(below, Bits256::from_limbs([a, b, c, d]), x.exp);
                let ratio = small::growth(small::fixed(d.wide().m, d.exp), below, true);
                let v = fine(d, ratio);
                let v = match op {
                    Log::Natural | Log::PlusOne => v,
                    Log::Decimal => v.ratio(Bounds::constant(LN10)),
                    Log::Binary => v.ratio(Bounds::constant(LN2)),
                };
                return self.decide(below, v, order(d) - small::EXTRA, r);
            }
        }
        let mut m = Bounds::decimal(x, -e);
        if matches!(op, Log::PlusOne) {
            m = m.plus(UNIT.shift(-e));
        }
        let (neg, v) = logarithm(m, e);
        let z = match op {
            Log::Natural | Log::PlusOne => v,
            Log::Decimal => v.ratio(Bounds::constant(LN10)),
            Log::Binary => v.ratio(Bounds::constant(LN2)),
        };
        self.decide(neg, z, 0, r)
    }

    /// Round integer powers of two directly where an exact result or
    /// a midpoint is possible. Higher powers have more than 71 digits
    /// with no removable decimal zeros.
    const fn binary_exp(self, x: Word, r: Rounding) -> Option<Answer> {
        let Ok(n) = x.integer_magnitude() else {
            return None;
        };
        let v = if x.neg && n <= 103 {
            Value::new(false, narrow(power(word(5), n as u32)), -(n as i64))
        } else if !x.neg && n <= 236 {
            Value::new(false, Wide::ONE.wrapping_shl(n as usize), 0)
        } else {
            return None;
        };
        // Most of these fit without rounding.
        if let Some((x, flags)) = value::<T, N>(&v, r) {
            return Some((Word::from_limbs(x), flags));
        }
        Some(self.round(&v, r))
    }

    /// Keep the decade separate even when the exponential would exceed
    /// the destination. Form differences before issuing any range flags.
    const fn exp(self, x: Word, op: Exp, r: Rounding) -> Answer {
        // 1 - tanh(x) < 2 exp(-2x) < 10^-(p + 1) for x > 1.25 (p + 4).
        if matches!(op, Exp::Tanh)
            && regular(x)
            && x.exp > -(T::P as i64)
            && x.magnitude(Word::finite(false, 5 * (T::P as u128 + 4) / 4, 0))
                .is_gt()
        {
            return self.beside(Word::finite(x.neg, 1, 0), false, r);
        }
        if regular(x)
            && let Some(answer) = self.attempt(Op::Exp(op, x.arg()), r)
        {
            return answer;
        }
        if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
            return quiet(x);
        }
        let odd = matches!(op, Exp::Sinh | Exp::Tanh);
        if matches!(x.kind, Kind::Infinite) {
            return match op {
                Exp::Tanh => integer(x.neg, 1),
                Exp::MinusOne if x.neg => integer(true, 1),
                Exp::Natural | Exp::Binary if x.neg => integer(false, 0),
                _ => infinity(odd && x.neg, Status::EMPTY),
            };
        }
        if x.coeff.const_is_zero() {
            return if odd || matches!(op, Exp::MinusOne) {
                (x, Status::EMPTY)
            } else {
                integer(false, 1)
            };
        }
        let e = order(x);
        let one = Word::finite(false, 1, 0);
        let hyperbolic = matches!(op, Exp::Sinh | Exp::Cosh | Exp::Tanh);
        // The even series start with a quadratic correction.
        let p = T::P as i64;
        if e < -(if hyperbolic { p / 2 + 3 } else { p + 2 }) {
            return match op {
                Exp::Natural | Exp::Binary => self.beside(one, !x.neg, r),
                Exp::MinusOne => self.beside(x, !x.neg, r),
                Exp::Sinh => self.beside(x, true, r),
                Exp::Cosh => self.beside(one, true, r),
                Exp::Tanh => self.beside(x, false, r),
            };
        }
        if e < -16 && !matches!(op, Exp::Binary) {
            let a = small::fixed(x.wide().m, x.exp);
            let one = small::one();
            return match op {
                Exp::Sinh => self.small_odd(x, Even::Sinh, r),
                Exp::Tanh => self.small_odd(x, Even::Tanh, r),
                Exp::Cosh => {
                    self.beside_one(Even::Cosh.at(fine_square(x)).wrapping_sub(one), true, r)
                }
                Exp::MinusOne => self.small(x, small::growth(a, x.neg, false), r),
                _ => self.beside_one(small::mul(a, small::growth(a, x.neg, false)), !x.neg, r),
            };
        }
        if (e >= 2 && matches!(op, Exp::Tanh))
            || (matches!(op, Exp::MinusOne)
                && x.neg
                && x.magnitude(Word::finite(false, 3 * (T::P as u128 + 4), 0))
                    .is_gt())
        {
            return self.beside(Word::finite(x.neg, 1, 0), false, r);
        }
        // 2^6000000 already exceeds decimal256, and its reciprocal
        // lies below half the least positive subnormal.
        if e >= 7 || x.magnitude(Word::finite(false, 6_000_000, 0)).is_gt() {
            let tiny = x.neg && matches!(op, Exp::Natural | Exp::Binary);
            let exponent = if tiny { -2_000_000 } else { 2_000_000 };
            return self.round(&Value::new(x.neg && odd, Wide::ONE, exponent), r);
        }
        let mut a = Bounds::decimal(x, 0);
        if matches!(op, Exp::Binary) {
            if let Some(answer) = self.binary_exp(x, r) {
                return answer;
            }
            a = a.times(Bounds::constant(LN2));
        }
        let (m, k) = a.exp();
        let (z, shift) = match op {
            Exp::Natural | Exp::Binary if x.neg => (UNIT.ratio(m), -k),
            Exp::Natural | Exp::Binary => (m, k),
            Exp::MinusOne if x.neg => (UNIT.minus(UNIT.ratio(m).shift(-k)), 0),
            Exp::MinusOne => (m.minus(UNIT.shift(-k)), k),
            Exp::Sinh | Exp::Cosh | Exp::Tanh => {
                let inv = UNIT.ratio(m).shift(-2 * k);
                let two = word(2);
                if matches!(op, Exp::Cosh) {
                    (m.plus(inv).divide(two), k)
                } else if matches!(op, Exp::Sinh) {
                    (m.minus(inv).divide(two), k)
                } else {
                    (m.minus(inv).ratio(m.plus(inv)), 0)
                }
            }
        };
        self.decide(x.neg && (odd || matches!(op, Exp::MinusOne)), z, shift, r)
    }
}

/// Enclose atan(a/b) for a right triangle with a hypotenuse of
/// at least one. One leg has magnitude >= 1/sqrt(2), so errors in
/// the legs perturb the angle by at most twice their sum. Each of
/// eight half-angle steps contracts by <= 1/2 and adds <4 units
/// (square, integer root and division). The final odd series at
/// |x| < 1/256 has <32 terms, each with error <16 units. Multiplying
/// by 256 and reflecting about π/2 costs <10^6 units in all.
const fn angle(a: Bounds, b: Bounds) -> Bounds {
    let err =
        a.hi.wrapping_sub(a.lo)
            .wrapping_add(b.hi.wrapping_sub(b.lo))
            .wrapping_shl(1)
            .wrapping_add(word(1_000_000));
    Bounds::around(elementary::angle(a.lo, b.lo), err)
}

impl<T: Layout<N>, const N: usize> Math<T, N> {
    /// The stored reciprocal of a full turn supplies 160 fractional
    /// digits after the exponent shift. A coefficient below 10^34
    /// amplifies the discarded tail by <10^34, so the angular error
    /// is <630 workspace units even across a quadrant boundary.
    /// Reflection and the truncated π contribute <4 more. On [0, π/4]
    /// each Taylor recurrence contracts by <1/3 and introduces <3
    /// units of error for its fixed argument. Fewer than 64 terms
    /// survive. Bound the final absolute error of either component by
    /// 4096 units in this case. See trig_error for larger coefficients.
    const fn component<const HALF_TURNS: bool>(
        self,
        x: Word,
        op: Trig,
        r: Rounding,
        large: Option<Int>,
    ) -> Answer {
        if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
            return quiet(x);
        }
        if matches!(x.kind, Kind::Infinite) {
            return INVALID;
        }
        if x.coeff.const_is_zero() {
            return if matches!(op, Trig::Cos) {
                integer(false, 1)
            } else {
                (x, Status::EMPTY)
            };
        }
        let e = order(x);
        if !HALF_TURNS
            && e >= -(T::P as i64 / 2 + 3)
            && T::P <= 16
            && matches!(r, Rounding::HalfEven)
            && let Some(small) = x.compact()
            && let Some(v) = elementary::try_trig(op, small, T::P)
        {
            return (v.math_word(), Status(Status::INEXACT.0 | Status::ROUNDED.0));
        }
        let fast = if HALF_TURNS {
            Op::HalfTurns(op, x.arg())
        } else {
            Op::Radians(op, x.arg())
        };
        if let Some(answer) = self.attempt(fast, r) {
            return answer;
        }
        if e < -(T::P as i64 / 2 + 3) && (!HALF_TURNS || matches!(op, Trig::Cos) || e < -40) {
            if matches!(op, Trig::Cos) {
                return self.beside(Word::finite(false, 1, 0), false, r);
            }
            if !HALF_TURNS {
                return self.beside(x, matches!(op, Trig::Tan), r);
            }
            // sin(πx) / 10^e differs from πx / 10^e by at most
            // (10π)^3 * 10^(2e) / 6. Preserve the relative correction
            // even when the unscaled argument is below the workspace.
            let m = Bounds::decimal(x, -e).times(Bounds::constant(PI));
            let delta = UNIT.shift(2 * e + 4);
            return self.decide(
                x.neg,
                Bounds {
                    lo: m.lo.wrapping_sub(delta.hi),
                    hi: m.hi,
                },
                e,
                r,
            );
        }
        if e < -16 && !HALF_TURNS {
            return match op {
                Trig::Sin => self.small_odd(x, Even::Sin, r),
                Trig::Tan => self.small_odd(x, Even::Tan, r),
                Trig::Cos => {
                    let v = Even::Cos.at(fine_square(x));
                    self.beside_one(small::one().wrapping_sub(v), false, r)
                }
            };
        }
        let (q, a) = if HALF_TURNS {
            if x.exp >= 0 {
                return if matches!(op, Trig::Cos) {
                    integer(x.exp == 0 && x.coeff.as_limbs()[0] & 1 != 0, 1)
                } else {
                    integer(x.neg, 0)
                };
            }
            let twice = Bounds::decimal(x, 0).lo.wrapping_shl(1);
            let (n, fraction) = div_rem(twice, ONE);
            let q = n.as_limbs()[0] as u8 & 3;
            if fraction.const_is_zero() {
                return if matches!(op, Trig::Cos) {
                    integer(q == 2, (q & 1 == 0) as u128)
                } else {
                    integer(x.neg ^ (q == 3), (q & 1 != 0) as u128)
                };
            }
            let distance = elementary::nearer(fraction, ONE);
            if lt(distance, ten(112)) {
                let offset = elementary::turn_offset(distance);
                return self.near_axis(x, op, r, q, lt(distance, fraction), offset);
            }
            (q, quotient(product(fraction, PI), ONE.wrapping_shl(1)))
        } else {
            let Some(reduced) = elementary::radians(x.elementary(), large) else {
                return UNCERTAIN;
            };
            // A coefficient of up to 34 digits stays far enough from an axis.
            if T::P > 34
                && elementary::near_axis(reduced.1)
                && let Some(offset) = elementary::axis_offset(x.elementary())
            {
                let far = lt(ONE, reduced.1);
                return self.near_axis(x, op, r, reduced.0, far, offset);
            }
            reduced
        };
        self.trig_component(x, op, r, q, a)
    }

    /// Radians within the built-in reciprocal table.
    const fn trig(self, x: Word, op: Trig, r: Rounding) -> Answer {
        self.component::<false>(x, op, r, None)
    }

    /// Half-turns always have a finite decimal reduction.
    const fn half_turn(self, x: Word, op: Trig, r: Rounding) -> Answer {
        self.component::<true>(x, op, r, None)
    }

    /// The packed reciprocal and adaptive fallback serve decimal256 only.
    #[cfg(feature = "alloc")]
    fn extended_trig(self, x: Word, op: Trig, r: Rounding) -> Answer {
        if !matches!(x.kind, Kind::Finite)
            || x.coeff.const_is_zero()
            || elementary::can_reduce(x.elementary())
        {
            return self.trig(x, op, r);
        }
        let Some(m) = crate::math::window::fixed(x.exp) else {
            return UNCERTAIN;
        };
        let answer = self.component::<false>(x, op, r, Some(m));
        if answer.1.contains(Status::INSUFFICIENT_STORAGE)
            && let Some(pair) = x.elementary().large(T::P)
        {
            return large_answer(&pair, op, r);
        }
        answer
    }

    /// Evaluate next to a multiple of a quarter turn. The flag selects the
    /// far end of quadrant q. One component is the sine of the offset.
    /// The other differs from one by at most half the squared offset.
    const fn near_axis(
        self,
        x: Word,
        op: Trig,
        r: Rounding,
        q: u8,
        far: bool,
        offset: Offset,
    ) -> Answer {
        let sn = x.neg ^ (q >= 2);
        let cn = q == 1 || q == 2;
        // Sine vanishes at the near end of even quadrants.
        let sine = (q & 1 == 0) ^ far;
        match op {
            Trig::Tan => self.axis(sn ^ cn, offset, Even::Tan, !sine, r),
            Trig::Sin if sine => self.axis(sn, offset, Even::Sin, false, r),
            Trig::Cos if !sine => self.axis(cn, offset, Even::Sin, false, r),
            _ => {
                let neg = if matches!(op, Trig::Sin) { sn } else { cn };
                if offset.invisible(T::P) {
                    return self.beside(Word::finite(neg, 1, 0), false, r);
                }
                // An irrational square leaves no exact ties to resolve.
                let v = Even::Cos.at(small::square(offset.a, offset.k));
                let v = Bounds::around(v, word(2 * small::ERROR));
                self.decide(neg, v, -small::EXTRA, r)
            }
        }
    }

    /// Evaluate one component with the fixed series and its rounding bounds.
    const fn trig_component(self, x: Word, op: Trig, r: Rounding, q: u8, a: Int) -> Answer {
        let (sn, s, cn, c) = elementary::series(x.neg, q, a);
        let err = trig_error(x);
        let s = Bounds::around(s, err);
        let mut c = Bounds::around(c, err);
        match op {
            Trig::Sin => self.decide(sn, s, 0, r),
            Trig::Cos => self.decide(cn, c, 0, r),
            Trig::Tan if c.lo.const_is_zero() => UNCERTAIN,
            Trig::Tan => {
                let mut k = 0;
                while lt(c.lo, ten(127)) {
                    c = c.shift(1);
                    k += 1;
                }
                self.decide(sn ^ cn, s.ratio(c), k, r)
            }
        }
    }

    /// Reuse the reduction, square and power series for both components.
    /// Tiny arguments need the separate one-sided rounding rules above.
    const fn pair(self, x: Word, r: Rounding, large: Option<Int>) -> (Answer, Answer) {
        if !matches!(x.kind, Kind::Finite)
            || x.coeff.const_is_zero()
            || order(x) < -(T::P as i64 / 2 + 3)
        {
            return (
                self.component::<false>(x, Trig::Sin, r, large),
                self.component::<false>(x, Trig::Cos, r, large),
            );
        }
        if T::P <= 16
            && matches!(r, Rounding::HalfEven)
            && let Some(small) = x.compact()
            && let Some((s, c)) = elementary::try_sin_cos(small, T::P)
        {
            let flags = Status(Status::INEXACT.0 | Status::ROUNDED.0);
            return ((s.math_word(), flags), (c.math_word(), flags));
        }
        if let Some(pair) = self.attempt_pair(x.arg(), r) {
            return pair;
        }
        let Some((q, a)) = elementary::radians(x.elementary(), large) else {
            return (UNCERTAIN, UNCERTAIN);
        };
        if order(x) < -16 || (T::P > 34 && elementary::near_axis(a)) {
            return (
                self.component::<false>(x, Trig::Sin, r, large),
                self.component::<false>(x, Trig::Cos, r, large),
            );
        }
        let (sn, s, cn, c) = elementary::series(x.neg, q, a);
        let err = trig_error(x);
        let sin = self.decide(sn, Bounds::around(s, err), 0, r);
        let cos = self.decide(cn, Bounds::around(c, err), 0, r);
        (sin, cos)
    }

    /// Shared reduction inside the table.
    const fn sin_cos(self, x: Word, r: Rounding) -> (Answer, Answer) {
        self.pair(x, r, None)
    }

    /// Resolve both components using a single extended window.
    #[cfg(feature = "alloc")]
    fn extended_sin_cos(self, x: Word, r: Rounding) -> (Answer, Answer) {
        if !matches!(x.kind, Kind::Finite)
            || x.coeff.const_is_zero()
            || elementary::can_reduce(x.elementary())
        {
            return self.sin_cos(x, r);
        }
        let Some(m) = crate::math::window::fixed(x.exp) else {
            return (UNCERTAIN, UNCERTAIN);
        };
        let (sin, cos) = self.pair(x, r, Some(m));
        if (sin.1 | cos.1).contains(Status::INSUFFICIENT_STORAGE)
            && let Some(pair) = x.elementary().large(T::P)
        {
            return (
                large_answer(&pair, Trig::Sin, r),
                large_answer(&pair, Trig::Cos, r),
            );
        }
        (sin, cos)
    }

    /// Apply domain and endpoint rules before forming a square root
    /// or dividing by a quantity that can vanish.
    const fn inverse(self, x: Word, op: Inverse, r: Rounding) -> Answer {
        /// Quarter turn, needed only by a few arguments.
        const fn half_pi() -> Bounds {
            Bounds::constant(PI).divide(word(2))
        }

        if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
            return quiet(x);
        }
        let pi = Bounds::constant(PI);
        if matches!(x.kind, Kind::Infinite) {
            return match op {
                Inverse::Atan => self.decide(x.neg, half_pi(), 0, r),
                Inverse::Asinh => (x, Status::EMPTY),
                Inverse::Acosh if !x.neg => (x, Status::EMPTY),
                _ => INVALID,
            };
        }
        if x.coeff.const_is_zero() {
            return match op {
                Inverse::Acos => self.decide(false, half_pi(), 0, r),
                Inverse::Acosh => INVALID,
                _ => (x, Status::EMPTY),
            };
        }
        let cmp = if matches!(op, Inverse::Atan | Inverse::Asinh) {
            core::cmp::Ordering::Less
        } else {
            x.magnitude(Word::finite(false, 1, 0))
        };
        if matches!(op, Inverse::Acosh) && (x.neg || cmp.is_lt())
            || cmp.is_gt() && matches!(op, Inverse::Asin | Inverse::Acos | Inverse::Atanh)
        {
            return INVALID;
        }
        if cmp.is_eq() {
            match op {
                Inverse::Acos if x.neg => return self.decide(false, pi, 0, r),
                Inverse::Acos | Inverse::Acosh => return integer(false, 0),
                Inverse::Asin => return self.decide(x.neg, half_pi(), 0, r),
                Inverse::Atanh => return infinity(x.neg, Status::DIVISION_BY_ZERO),
                _ => {}
            }
        }
        if let Some(answer) = self.attempt(Op::Inverse(op, x.arg()), r) {
            return answer;
        }
        let e = order(x);
        if e < -(T::P as i64 / 2 + 3) && !matches!(op, Inverse::Acos) {
            return self.beside(x, matches!(op, Inverse::Asin | Inverse::Atanh), r);
        }
        if e < -16 {
            let f = match op {
                Inverse::Asin => Some(Even::Asin),
                Inverse::Atan => Some(Even::Atan),
                Inverse::Asinh => Some(Even::Asinh),
                Inverse::Atanh => Some(Even::Atanh),
                Inverse::Acos | Inverse::Acosh => None,
            };
            if let Some(f) = f {
                return self.small_odd(x, f, r);
            }
        }
        if let Some((_, d)) = small::near_one(x.wide().m, x.exp)
            && (matches!(op, Inverse::Acosh) || matches!(op, Inverse::Acos) && !x.neg)
        {
            return self.near_unit(d, x.exp, op, r);
        }
        let k = if e > 0 { e } else { 0 };
        let a = Bounds::decimal(x, -k);
        let b = UNIT.shift(-k);
        let value = match op {
            Inverse::Atan => angle(a, b),
            Inverse::Asin | Inverse::Acos => {
                let c = UNIT.minus(a.times(a)).sqrt();
                if matches!(op, Inverse::Asin) {
                    angle(a, c)
                } else {
                    let v = angle(c, a);
                    return self.decide(false, if x.neg { pi.minus(v) } else { v }, 0, r);
                }
            }
            Inverse::Asinh | Inverse::Acosh => {
                let square = a.times(a);
                let delta = b.times(b);
                let root = if matches!(op, Inverse::Asinh) {
                    square.plus(delta).sqrt()
                } else {
                    square.minus(delta).sqrt()
                };
                logarithm(a.plus(root), k).1
            }
            Inverse::Atanh => {
                // 1 - |x| is exact and at least 10^-70 here. Normalize
                // it so the logarithm always starts with a small mantissa.
                let mut m = UNIT.minus(a);
                let mut shift = 0;
                while lt(m.lo, ONE) {
                    m = m.shift(1);
                    shift -= 1;
                }
                UNIT.plus(a)
                    .ln()
                    .plus(logarithm(m, shift).1)
                    .divide(word(2))
            }
        };
        self.decide(x.neg, value, 0, r)
    }
}

impl<T: Layout<N>, const N: usize> Math<T, N> {
    /// acos(1-d) = 2 asin(sqrt(d/2)) and acosh(1+d) = 2 asinh(sqrt(d/2)).
    /// With z = sqrt(2d), both equal z times the normalized odd series at
    /// the exact square d/2. The root and its scale cost <2 units.
    const fn near_unit(self, d: Wide, e: i64, op: Inverse, r: Rounding) -> Answer {
        let order = crate::bounded::digits(d) - 1 + e;
        let k = order.div_euclid(2);
        // 2d = m * 10^(2k) with 2 <= m < 200.
        let mut m = small::significand(d).wrapping_shl(1);
        if order.rem_euclid(2) != 0 {
            m = product(m, word(10));
        }
        let root = isqrt(product(m, small::one()));
        let f = if matches!(op, Inverse::Acos) {
            Even::Asin
        } else {
            Even::Asinh
        };
        let v = small::mul(root, f.at(small::fixed(d, e).wrapping_shr(1)));
        // The root is below 15.
        let v = Bounds::around(v, word(16 * small::ERROR));
        self.decide(false, v, k - small::EXTRA, r)
    }

    /// Choose the quadrant before division. Tiny positive ratios need
    /// the sign of the cubic correction, even for exact halfway quotients.
    pub(super) const fn polar(self, y: Word, x: Word, r: Rounding) -> Answer {
        if regular(x)
            && regular(y)
            && let Some(answer) = self.attempt(Op::Polar(y.arg(), x.arg()), r)
        {
            return answer;
        }
        if matches!(y.kind, Kind::Quiet | Kind::Signaling)
            || matches!(x.kind, Kind::Quiet | Kind::Signaling)
        {
            return quiet(
                if matches!(y.kind, Kind::Signaling)
                    || (matches!(y.kind, Kind::Quiet) && !matches!(x.kind, Kind::Signaling))
                {
                    y
                } else {
                    x
                },
            );
        }
        let pi = Bounds::constant(PI);
        let xi = matches!(x.kind, Kind::Infinite);
        let yi = matches!(y.kind, Kind::Infinite);
        let a = if xi && yi {
            pi.divide(word(4))
        } else if xi || (!yi && y.coeff.const_is_zero()) {
            return if x.neg {
                self.decide(y.neg, pi, 0, r)
            } else {
                integer(y.neg, 0)
            };
        } else if yi || x.coeff.const_is_zero() {
            pi.divide(word(2))
        } else {
            let (ey, ex) = (order(y), order(x));
            if ey - ex < -(T::P as i64 + 1) && !x.neg {
                // The ratio t is below 10^(-p-1) and the relative correction
                // below t^2/3. A boundary b has at most p+1 digits, so an
                // inexact ratio differs from it by |y-bx|/(bx) >= 10^(-2p-1)
                // relative, unless it is exactly on that boundary.
                let mut v = Value::guarded_quotient(y.wide(), x.wide(), 84);
                if !v.tail {
                    let extra = 85 - crate::bounded::digits(v.m);
                    let extra = if extra > 0 { extra } else { 0 };
                    v.m = crate::bounded::scale_256(v.m, extra as u32).wrapping_sub(Wide::ONE);
                    v.e -= extra;
                    v.tail = true;
                }
                return self.round(&v, r);
            }
            if ey - ex < -17 && !x.neg {
                // The quotient of two significands lies in (0.1, 10). Its
                // truncation costs one unit before the correction factor.
                let m = quotient(
                    product(small::significand(y.wide().m), small::one()),
                    small::significand(x.wide().m),
                );
                let k = ey - ex;
                let t = quotient(m, ten(-k));
                let v = small::mul(m, Even::Atan.at(small::mul(t, t)));
                let v = Bounds::around(v, word(10 * small::ERROR + 2));
                return self.decide(y.neg, v, k - small::EXTRA, r);
            }
            let k = if ex > ey { ex } else { ey };
            angle(Bounds::decimal(y, -k), Bounds::decimal(x, -k))
        };
        self.decide(y.neg, if x.neg { pi.minus(a) } else { a }, 0, r)
    }
}

/// Radian methods also expose a shared-reduction pair.
macro_rules! rounded_radians {
    ([$($q:ident)?] $trig:ident,$pair:ident) => {
        /// Sine in radians with directed rounding and flags.
        pub $($q)? fn sin_round(self,r:Rounding)->(Self,Status){
            Self::math_result(Self::MATH.$trig(self.fields().math_word(),Trig::Sin,r))
        }
        /// Cosine in radians with directed rounding and flags.
        pub $($q)? fn cos_round(self,r:Rounding)->(Self,Status){
            Self::math_result(Self::MATH.$trig(self.fields().math_word(),Trig::Cos,r))
        }
        /// Tangent in radians with directed rounding and flags.
        pub $($q)? fn tan_round(self,r:Rounding)->(Self,Status){
            Self::math_result(Self::MATH.$trig(self.fields().math_word(),Trig::Tan,r))
        }
        /// Sine and cosine with individual status flags after one reduction.
        pub $($q)? fn sin_cos_round(self,r:Rounding)->((Self,Status),(Self,Status)){
            let (s,c)=Self::MATH.$pair(self.fields().math_word(),r);
            (Self::math_result(s),Self::math_result(c))
        }
    };
}

/// Declare each group once for generic callers and all interchange word types.
macro_rules! operations {
    (@bind DecimalTrigRound,$t:ident)=>{radians!($t,rounded_radians);};
    (@bind $group:ident,$t:ident)=>{};
    (@extra DecimalTrigRound) => {
        /// Sine in radians.
        fn sin_round(self, mode:Rounding)->(Self,Status);
        /// Cosine in radians.
        fn cos_round(self, mode:Rounding)->(Self,Status);
        /// Tangent in radians.
        fn tan_round(self, mode:Rounding)->(Self,Status);
        /// Polar angle of (x, self), in radians.
        fn atan2_round(self, x: impl crate::DecimalEncoding<Bits = Self::Bits>, mode: Rounding) -> (Self, Status);
        /// Sine and cosine, each with its own status.
        fn sin_cos_round(self, mode: Rounding) -> ((Self, Status), (Self, Status));
    };
    (@extra $group:ident) => {};
    (@forward DecimalTrigRound) => {
        fn sin_round(self,mode:Rounding)->(Self,Status){ self.sin_round(mode) }
        fn cos_round(self,mode:Rounding)->(Self,Status){ self.cos_round(mode) }
        fn tan_round(self,mode:Rounding)->(Self,Status){ self.tan_round(mode) }
        fn atan2_round(self, x: impl crate::DecimalEncoding<Bits = Self::Bits>, mode: Rounding) -> (Self, Status) {
            self.atan2_round(x, mode)
        }

        fn sin_cos_round(self, mode: Rounding) -> ((Self, Status), (Self, Status)) {
            self.sin_cos_round(mode)
        }
    };
    (@forward $group:ident) => {};
    ($(#[$meta:meta])* $group:ident {
        $($(#[$doc:meta])* $method:ident => $kernel:ident($($arg:expr),*);)*
    }) => {
        $(#[$meta])*
        ///
        /// An unresolved rounding returns a quiet NaN and
        /// [`Status::INSUFFICIENT_STORAGE`]. Conditions are per operation.
        pub trait $group: crate::DecimalInterchange {
            operations!(@extra $group);
            $(
                $(#[$doc])*
                fn $method(self, mode: Rounding) -> (Self, Status);
            )*
        }

        macro_rules! implement {
            ($t:ident) => {
                impl super::$t {
                    operations!(@bind $group,$t);
                    $(
                        $(#[$doc])*
                        ///
                        /// Returns a quiet NaN with [`Status::INSUFFICIENT_STORAGE`]
                        /// if the working interval straddles a rounding boundary.
                        pub const fn $method(self, mode: Rounding) -> (Self, Status) {
                            Self::math_result(Self::MATH.$kernel(self.fields().math_word(), $($arg,)* mode))
                        }
                    )*
                }
                impl $group for super::$t {
                    operations!(@forward $group);
                    $(
                        fn $method(self, mode: Rounding) -> (Self, Status) {
                            self.$method(mode)
                        }
                    )*
                }
            };
        }
        implement!(Bid32);
        implement!(Bid64);
        implement!(Bid96);
        implement!(Bid128);
        implement!(Dpd32);
        implement!(Dpd64);
        implement!(Dpd96);
        implement!(Dpd128);
        implement!(Bid256);implement!(Dpd256);
    };
}

operations! {
    /// Directed exponentials and logarithms on IEEE formats.
    /// Logarithms of zero signal division by zero. Negative arguments
    /// of ordinary real logarithms signal invalid operation.
    ///
    /// ```
    /// use decimal::{Bid64, DecimalExpRound, Rounding, Status};
    ///
    /// fn bounds<T: DecimalExpRound>(x: T) -> (T, T) {
    ///     (x.ln_round(Rounding::Floor).0, x.ln_round(Rounding::Ceiling).0)
    /// }
    /// let (lo, hi) = bounds("2".parse::<Bid64>()?);
    /// assert_eq!(lo.next_up(), hi);
    /// assert_eq!(Bid64::ONE.ln_round(Rounding::Down), (Bid64::ZERO, Status::EMPTY));
    /// # Ok::<(), decimal::ParseError>(())
    /// ```
    DecimalExpRound {
        /// Natural exponential with directed rounding and flags.
        exp_round => exp(Exp::Natural);
        /// Two raised to this power with directed rounding and flags.
        exp2_round => exp(Exp::Binary);
        /// Natural exponential minus one, retaining cancellation near zero.
        exp_m1_round => exp(Exp::MinusOne);
        /// Natural logarithm with directed rounding and flags.
        ln_round => log(Log::Natural);
        /// Natural logarithm of one plus this number.
        ln_1p_round => log(Log::PlusOne);
        /// Base-two logarithm with directed rounding and flags.
        log2_round => log(Log::Binary);
        /// Base-ten logarithm with directed rounding and flags.
        log10_round => log(Log::Decimal);
    }
}

operations! {
    /// IEEE trigonometric operations with explicit rounding and flags.
    /// Angles are measured in radians except in the half-turn operations.
    DecimalTrigRound {
        /// Sine in half turns with exact reduction of multiples of one half.
        sin_pi_round => half_turn(Trig::Sin);
        /// Cosine in half turns with exact reduction of multiples of one half.
        cos_pi_round => half_turn(Trig::Cos);
        /// Inverse sine in radians.
        asin_round => inverse(Inverse::Asin);
        /// Inverse cosine in radians.
        acos_round => inverse(Inverse::Acos);
        /// Inverse tangent in radians.
        atan_round => inverse(Inverse::Atan);
    }
}

operations! {
    /// IEEE hyperbolic functions with explicit rounding and flags.
    DecimalHyperbolicRound {
        /// Hyperbolic sine.
        sinh_round => exp(Exp::Sinh);
        /// Hyperbolic cosine.
        cosh_round => exp(Exp::Cosh);
        /// Hyperbolic tangent.
        tanh_round => exp(Exp::Tanh);
        /// Inverse hyperbolic sine.
        asinh_round => inverse(Inverse::Asinh);
        /// Inverse hyperbolic cosine.
        acosh_round => inverse(Inverse::Acosh);
        /// Inverse hyperbolic tangent. Both endpoints signal division by zero.
        atanh_round => inverse(Inverse::Atanh);
    }
}
