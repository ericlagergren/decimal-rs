//! Select a fast kernel for operands inside its domain.
//!
//! None sends an operation to the wide workspace, which handles special
//! values, domain errors and results fixed by a tiny or huge argument.

use super::{
    Input, Trig,
    approx::{Arg, Exp, Inverse, Log, Op},
    integral,
    kernel::some,
};
use crate::{Kind, interchange::Decoded};

/// Finite and nonzero with a coefficient of at most four words.
#[inline]
const fn regular(x: &Input) -> Option<Arg> {
    let [a, b, c, d, e, f, g, h] = x.coeff.into_limbs();
    if !matches!(x.kind, Kind::Finite) || a | b | c | d == 0 || e | f | g | h != 0 {
        return None;
    }
    Some(Arg {
        neg: x.neg,
        c: [a, b, c, d],
        exp: x.exp,
    })
}

/// Below 10^-40 the correction to the leading term is too small for the
/// wide path, which then keeps the quantum of the operand.
#[inline]
const fn visible(x: &Input) -> Option<Arg> {
    let a = some!(regular(x));
    if a.exp >= -40 || x.wide().adjusted() >= -40 {
        return Some(a);
    }
    None
}

/// Order of a magnitude relative to one.
const fn unit(x: &Input) -> core::cmp::Ordering {
    x.magnitude(Decoded::finite(false, 1, 0))
}

/// Magnitude strictly below one.
const fn fraction(x: &Input) -> Option<Arg> {
    if unit(x).is_lt() { visible(x) } else { None }
}

/// Strictly positive operand.
#[inline]
const fn positive(x: &Input) -> Option<Arg> {
    if x.neg { None } else { regular(x) }
}

/// Wrap functions with a common operand check.
macro_rules! plans {
    ($($(#[$doc:meta])* $name:ident($check:ident) => $variant:ident($op:expr);)*) => {
        $(
            $(#[$doc])*
            #[inline]
            pub(crate) const fn $name(x: &Input) -> Option<Op> {
                Some(Op::$variant($op, some!($check(x))))
            }
        )*
    };
}
plans! {
    /// Natural exponential.
    exp(visible) => Exp(Exp::Natural);
    /// Base-two exponential.
    exp2(visible) => Exp(Exp::Binary);
    /// Natural exponential minus one.
    exp_m1(visible) => Exp(Exp::MinusOne);
    /// Hyperbolic sine.
    sinh(visible) => Exp(Exp::Sinh);
    /// Hyperbolic cosine.
    cosh(visible) => Exp(Exp::Cosh);
    /// Natural logarithm.
    ln(positive) => Log(Log::Natural);
    /// Base-two logarithm.
    log2(positive) => Log(Log::Binary);
    /// Base-ten logarithm.
    log10(positive) => Log(Log::Decimal);
    /// Sine in half turns.
    sin_pi(visible) => HalfTurns(Trig::Sin);
    /// Cosine in half turns.
    cos_pi(visible) => HalfTurns(Trig::Cos);
    /// Inverse sine.
    asin(fraction) => Inverse(Inverse::Asin);
    /// Inverse cosine.
    acos(fraction) => Inverse(Inverse::Acos);
    /// Inverse tangent.
    atan(visible) => Inverse(Inverse::Atan);
    /// Inverse hyperbolic sine.
    asinh(visible) => Inverse(Inverse::Asinh);
    /// Inverse hyperbolic tangent.
    atanh(fraction) => Inverse(Inverse::Atanh);
}

/// Function of an angle in radians.
#[inline]
pub(crate) const fn trig(op: Trig, x: &Input) -> Option<Op> {
    Some(Op::Radians(op, some!(visible(x))))
}

/// Angle of a shared sine and cosine.
#[inline]
pub(crate) const fn angle(x: &Input) -> Option<Arg> {
    visible(x)
}

/// The same kernel serves formats with an extended reduction.
#[cfg(feature = "alloc")]
#[inline]
pub(crate) const fn extended_trig(op: Trig, x: &Input) -> Option<Op> {
    trig(op, x)
}

/// Hyperbolic tangent. From 100 on the wide path returns an integer.
pub(crate) const fn tanh(x: &Input) -> Option<Op> {
    let a = some!(visible(x));
    if x.wide().adjusted() > 1 {
        return None;
    }
    Some(Op::Exp(Exp::Tanh, a))
}

/// Natural logarithm of one plus the operand.
pub(crate) const fn ln_1p(x: &Input) -> Option<Op> {
    let a = some!(visible(x));
    if a.neg && !unit(x).is_lt() {
        return None;
    }
    Some(Op::Log(Log::PlusOne, a))
}

/// Inverse hyperbolic cosine above one.
pub(crate) const fn acosh(x: &Input) -> Option<Op> {
    let a = some!(positive(x));
    if !unit(x).is_gt() {
        return None;
    }
    Some(Op::Inverse(Inverse::Acosh, a))
}

/// Polar angle.
pub(crate) const fn atan2(y: &Input, x: &Input) -> Option<Op> {
    let (a, b) = (some!(regular(y)), some!(regular(x)));
    // A small ratio in the first quadrant keeps the digits of the quotient.
    let gap = y.wide().adjusted() - x.wide().adjusted();
    if gap < -40 || gap > 40 {
        return None;
    }
    Some(Op::Polar(a, b))
}

/// Ratio of logarithms of positive operands. A unit base divides by zero,
/// which leaves no error bound.
pub(crate) const fn log_base(x: &Input, b: &Input) -> Option<Op> {
    Some(Op::LogBase(some!(positive(x)), some!(positive(b))))
}

/// Power with a nonzero finite base and exponent. A negative base needs an
/// integer exponent.
#[inline]
pub(crate) const fn pow(x: &Input, y: &Input) -> Option<Op> {
    let (a, b) = (some!(regular(x)), some!(regular(y)));
    let neg = a.neg && some!(integral(*y)).0;
    Some(Op::Pow(neg, a, b))
}
