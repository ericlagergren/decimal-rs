//! Elementary functions on bounded decimal operands.

/// Precomputed range reduction constants.
mod constants;

use ruint::aliases::U1024 as Int;

use self::constants::{E, LN2, LN10, ONE, PI, TURNS};
use crate::{
    Kind,
    bounded::{Value, Wide, isqrt},
    interchange::Decoded,
};

/// An elementary operand. Interchange fields stay compact outside this module.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Input {
    /// Sign bit, including negative zero.
    neg: bool,
    /// Finite or a special IEEE value.
    kind: Kind,
    /// Unbiased decimal exponent.
    exp: i64,
    /// Coefficient or diagnostic payload.
    coeff: Wide,
    /// Requested precision for roots and rational intermediates.
    precision: i64,
}

impl From<Decoded> for Input {
    fn from(x: Decoded) -> Self {
        Self {
            neg: x.neg,
            kind: x.kind,
            exp: x.exp,
            coeff: Wide::from(x.coeff),
            precision: 40,
        }
    }
}

impl From<Value> for Input {
    fn from(x: Value) -> Self {
        Self {
            neg: x.neg,
            kind: Kind::Finite,
            exp: x.e,
            coeff: x.m,
            precision: 77,
        }
    }
}

impl Input {
    /// Return the exact signed input.
    const fn wide(self) -> Value {
        Value::new(self.neg, self.coeff, self.exp)
    }

    /// Recover the original compact fields on the narrow path.
    fn compact(self) -> Decoded {
        Decoded {
            neg: self.neg,
            kind: self.kind,
            exp: self.exp,
            coeff: self.coeff.wrapping_to(),
        }
    }

    /// Compare against a positive, nonzero constant without expanding large exponents.
    fn magnitude(self, rhs: Decoded) -> core::cmp::Ordering {
        if self.precision == 40 {
            return self.compact().magnitude(rhs);
        }
        if self.coeff.is_zero() {
            return core::cmp::Ordering::Less;
        }
        self.wide()
            .adjusted()
            .cmp(&rhs.wide().adjusted())
            .then_with(|| {
                let e = self.exp.min(rhs.exp);
                (self.coeff * crate::bounded::ten((self.exp - e) as usize))
                    .cmp(&(Wide::from(rhs.coeff) * crate::bounded::ten((rhs.exp - e) as usize)))
            })
    }
}

/// Which component of the simultaneous sine and cosine series to return.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Trig {
    /// Sine.
    Sin,
    /// Cosine.
    Cos,
    /// Ratio of sine to cosine.
    Tan,
}

/// Unrounded intermediate or an exceptional value.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Output {
    /// Finite value with guard digits.
    Finite(Value),
    /// NaN or infinity.
    Special(Decoded),
    /// Insufficient reduction digits for a runtime scale.
    Range,
}

/// Decimal places in the fixed-point workspace. Integer products of
/// two scaled significands and the 160-digit reduction window fit in
/// 1024 bits. The decimal exponent stays separate for unbounded shifts.
const PLACES: i64 = 128;

/// A domain error in floating-point arithmetic.
const INVALID: Output = Output::Special(Decoded::special(false, Kind::Quiet));

/// A signed infinity, rejected by fixed-point targets.
const fn infinity(neg: bool) -> Output {
    Output::Special(Decoded::special(neg, Kind::Infinite))
}

/// Return a small integer with exponent zero.
fn integer(neg: bool, n: u128) -> Output {
    Output::Finite(Decoded::finite(neg, n, 0).wide())
}

/// Transfer up to 153 digits to the rounding step.
fn result(neg: bool, m: Int, e: i64) -> Output {
    if m.is_zero() {
        return integer(neg, 0);
    }
    let mut v = Value::new(neg, Wide::from(m), e - PLACES);
    v.strip((-v.e).max(0));
    Output::Finite(v)
}

/// Fixed-point product of two magnitudes.
fn mul(x: Int, y: Int) -> Int {
    x * y / ONE
}

/// Fixed-point ratio with nonzero denominator.
fn div(x: Int, y: Int) -> Int {
    x * ONE / y
}

/// Small decimal shift in the series workspace.
fn ten(n: i64) -> Int {
    Int::from(10).pow(Int::from(n))
}

/// Scale a magnitude whose adjusted exponent is at most 87.
fn scaled(m: Int, e: i64) -> Int {
    let k = PLACES + e;
    if k >= 0 {
        m * ten(k)
    } else if k < -200 {
        Int::ZERO
    } else {
        m / ten(-k)
    }
}

/// Evaluate log(m) by reducing to [1, 2) and summing the odd
/// powers of (m-1)/(m+1). Each term shrinks by at least a factor of nine.
fn log_mantissa(mut m: Int) -> Int {
    let mut z = Int::ZERO;
    while m >= ONE + ONE {
        z += LN2;
        m >>= 1usize;
    }
    let mut term = div(m - ONE, m + ONE);
    let square = mul(term, term);
    let mut k = 1u32;
    while !term.is_zero() {
        z += (term + term) / Int::from(k);
        term = mul(term, square);
        k += 2;
    }
    z
}

/// Split off the exact decimal exponent before computing the logarithm.
/// This keeps tiny inputs and powers of ten independent of the series scale.
fn logarithm(x: Input, base10: bool) -> (bool, Int) {
    let d = crate::bounded::digits(x.coeff) - 1;
    let e = x.exp + d;
    let a = Int::from(e.unsigned_abs()) * if base10 { ONE } else { LN10 };
    let mut b = log_mantissa(scaled(Int::from(x.coeff), -d));
    if base10 {
        b = div(b, LN10);
    }
    if e < 0 { (true, a - b) } else { (false, a + b) }
}

/// Beyond this exponent all formats have a known rounded value.
/// Pass it through the regular overflow and underflow machinery.
const fn extreme(neg: bool, tiny: bool) -> Output {
    Output::Finite(Value::new(
        neg,
        Wide::ONE,
        if tiny {
            -10_000_000_000
        } else {
            10_000_000_000
        },
    ))
}

/// Reduce modulo ln(10), sum exp(r/256), and undo the eight halvings.
/// Only the decade is adjusted for large arguments.
fn exponential(neg: bool, inverse: bool, x: Int) -> Output {
    if x > ONE * Int::from(6_000_000_000u64) {
        return extreme(neg, inverse);
    }
    let (q, r) = x.div_rem(LN10);
    let e = q.wrapping_to::<i64>();
    let r = r >> 8usize;
    let mut z = ONE;
    let mut term = ONE;
    let mut k = 1u32;
    while !term.is_zero() {
        term = mul(term, r) / Int::from(k);
        z += term;
        k += 1;
    }
    for _ in 0..8 {
        z = mul(z, z);
    }
    if inverse {
        result(neg, div(ONE, z), -e)
    } else {
        result(neg, z, e)
    }
}

/// Determine parity without expanding a large exponent. Return a small
/// magnitude too, for exact integer powers and preferred exponents.
fn integral(y: Input) -> Option<(bool, Option<u32>)> {
    if y.kind != Kind::Finite {
        return None;
    }
    if y.exp > 0 {
        return Some((
            false,
            u32::try_from(y.coeff)
                .ok()
                .and_then(|m| m.checked_mul(10u32.checked_pow(y.exp as u32)?)),
        ));
    }
    if y.exp < -76 {
        return None;
    }
    let d = crate::bounded::ten((-y.exp) as usize);
    if !(y.coeff % d).is_zero() {
        return None;
    }
    let n = y.coeff / d;
    Some((n.bit(0), u32::try_from(n).ok()))
}

/// Handle exact powers before using exp(y log |x|).
pub(crate) fn pow(x: Input, y: Input) -> Output {
    if let Some(z) = diagnostic(x, y) {
        return z;
    }
    let zero = x.kind == Kind::Finite && x.coeff.is_zero();
    if y.kind == Kind::Finite && y.coeff.is_zero() {
        return if zero { INVALID } else { integer(false, 1) };
    }
    let n = integral(y);
    if x.neg && !zero && n.is_none() {
        return INVALID;
    }
    let neg = x.neg && n.is_some_and(|(odd, _)| odd);
    if zero || x.kind == Kind::Infinite {
        return if zero == y.neg {
            infinity(neg)
        } else {
            integer(neg, 0)
        };
    }
    let order = x.magnitude(Decoded::finite(false, 1, 0));
    if let Some((_, Some(p))) = n
        && p <= 512
        && let Some(m) = x.coeff.checked_pow(Wide::from(p))
        && m < crate::bounded::ten(153)
    {
        let e = x.exp * i64::from(p);
        if !y.neg {
            return Output::Finite(Value::new(neg, m, e));
        }
        // A reciprocal can lie exactly on a fixed-scale midpoint.
        // Keep the integer remainder so logarithm error cannot move
        // it to the wrong side, e.g. 2^(-1) at scale zero.
        let shift = crate::bounded::digits(m) + x.precision;
        let (q, r) = ten(shift).div_rem(Int::from(m));
        let mut v = Value::new(neg, Wide::from(q), -e - shift);
        v.tail = !r.is_zero();
        if !v.tail {
            v.strip(shift);
        }
        return Output::Finite(v);
    }
    if order.is_eq() {
        return integer(neg, 1);
    }
    if y.kind == Kind::Infinite {
        return if order.is_gt() ^ y.neg {
            infinity(neg)
        } else {
            integer(neg, 0)
        };
    }
    if !y.neg && y.magnitude(Decoded::finite(false, 5, -1)).is_eq() {
        return Output::Finite(x.wide().sqrt(x.precision));
    }
    // A non-unit operand differs from one by at least 10^-77.
    if y.wide().adjusted() > 87 {
        return extreme(neg, order.is_lt() ^ y.neg);
    }
    let (negative, log) = logarithm(x, false);
    let factor = scaled(Int::from(y.coeff), y.exp);
    let Some(product) = log.checked_mul(factor) else {
        // A product exceeding 308 digits still has at least 88 after scaling.
        return extreme(neg, negative ^ y.neg);
    };
    exponential(neg, negative ^ y.neg, product / ONE)
}

/// Reduce |x| to a quadrant and a residual in [0, pi/2). Only digits
/// after the decimal point of 10^exp / (2 pi) affect the answer. The
/// coefficient has at most 77 digits, leaving 83 places for reduction.
fn reduce(x: Input) -> (u8, Int) {
    let mut m = Int::ZERO;
    let start = x.exp.max(0) as usize;
    let end = (x.exp + 160).max(0) as usize;
    for &digit in TURNS.iter().take(end).skip(start) {
        m = m * Int::from(10) + Int::from(digit - b'0');
    }
    let unit = ten(160);
    let (q, r) = (m * Int::from(x.coeff) * Int::from(4) % (unit << 2usize)).div_rem(unit);
    (q.wrapping_to(), (r * PI) / (unit << 1usize))
}

/// Simultaneous sine and cosine. Reflect about pi/4 to avoid cancellation
/// at odd multiples of pi/2.
fn trig(op: Trig, x: Input) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    if x.kind == Kind::Infinite {
        return INVALID;
    }
    // A runtime scale can exceed the stored range reduction digits.
    if !x.coeff.is_zero() && x.exp > TURNS.len() as i64 - 160 {
        return Output::Range;
    }
    if x.coeff.is_zero() || x.wide().adjusted() < -45 {
        return if op == Trig::Cos {
            integer(false, 1)
        } else {
            Output::Finite(x.wide())
        };
    }
    // Small arguments already lie in the first octant. Avoid losing
    // significant digits to an absolute range-reduction error near zero.
    let (q, mut a) = if x.wide().adjusted() < -1 {
        (0, scaled(Int::from(x.coeff), x.exp))
    } else {
        reduce(x)
    };
    let reflect = a > PI >> 2usize;
    if reflect {
        a = (PI >> 1usize) - a;
    }
    let square = mul(a, a);
    let (mut s, mut c) = (a, ONE);
    let (mut u, mut v) = (s, c);
    let mut k = 2u32;
    while !u.is_zero() || !v.is_zero() {
        u = mul(u, square) / Int::from(k * (k + 1));
        v = mul(v, square) / Int::from(k * (k - 1));
        if k & 2 != 0 {
            s -= u;
            c -= v;
        } else {
            s += u;
            c += v;
        }
        k += 2;
    }
    if reflect ^ (q & 1 != 0) {
        core::mem::swap(&mut s, &mut c);
    }
    let sn = x.neg ^ (q >= 2);
    let cn = q == 1 || q == 2;
    match op {
        Trig::Sin => result(sn, s, 0),
        Trig::Cos => result(cn, c, 0),
        Trig::Tan if c.is_zero() => infinity(sn ^ cn),
        Trig::Tan => {
            // Normalize the denominator before dividing near a pole.
            let mut e = 0;
            while c < ONE / Int::from(10) {
                c *= Int::from(10);
                e += 1;
            }
            result(sn ^ cn, div(s, c), e)
        }
    }
}

/// Compute atan(a/b) from nonnegative magnitudes. Taking reciprocals
/// and applying the half-angle identity keeps the series below 1/256.
fn angle(a: Int, b: Int) -> Int {
    if a.is_zero() {
        return Int::ZERO;
    }
    if b.is_zero() {
        return PI >> 1usize;
    }
    let mut x = div(a.min(b), a.max(b));
    for _ in 0..8 {
        x = div(x, ONE + isqrt(ONE * ONE + x * x));
    }
    let mut z = x;
    let square = mul(x, x);
    let mut k = 3u32;
    while !x.is_zero() {
        x = mul(x, square);
        let term = x / Int::from(k);
        if k & 2 != 0 {
            z -= term;
        } else {
            z += term;
        }
        k += 2;
    }
    z <<= 8usize;
    if a > b { (PI >> 1usize) - z } else { z }
}

/// Polar angle with signed axes and infinite arguments. Divide at
/// decimal precision before choosing a fixed scale for a small ratio.
pub(crate) fn atan2(y: Input, x: Input) -> Output {
    if let Some(z) = diagnostic(y, x) {
        return z;
    }
    let yi = y.kind == Kind::Infinite;
    let xi = x.kind == Kind::Infinite;
    let a = if yi && xi {
        PI >> 2usize
    } else if xi || (!yi && y.coeff.is_zero()) {
        Int::ZERO
    } else if yi || x.coeff.is_zero() {
        PI >> 1usize
    } else {
        let v = if x.precision == 77 {
            Value::long_quotient(y.wide(), x.wide(), 84)
        } else {
            Value::quotient(y.compact(), x.compact(), 84)
        };
        if v.adjusted() < -45 && !x.neg {
            // atan(t) is just below t for positive t. A true midpoint
            // therefore rounds toward zero, even for a subnormal.
            let mut v = v;
            if !v.tail {
                // Exact division can strip the quotient down to one digit.
                // Restore guard digits before borrowing so even a 77-digit
                // destination discards the borrowed unit. The quotient
                // starts with at most 86 digits and stays within U512.
                let extra = (85 - crate::bounded::digits(v.m)).max(0);
                v.m = v.m * crate::bounded::ten(extra as usize) - Wide::ONE;
                v.e -= extra;
                v.tail = true;
            }
            return Output::Finite(v);
        }
        if v.adjusted() > x.precision.max(45) {
            PI >> 1usize
        } else {
            angle(scaled(Int::from(v.m), v.e), ONE)
        }
    };
    result(y.neg, if x.neg { PI - a } else { a }, 0)
}

/// Inverse sine and cosine share a right triangle. Subtract the
/// squares before taking the root to preserve accuracy near one.
fn inverse(x: Input, cosine: bool) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    if x.magnitude(Decoded::finite(false, 1, 0)).is_gt() {
        return INVALID;
    }
    if !cosine && (x.coeff.is_zero() || x.wide().adjusted() < -45) {
        return Output::Finite(x.wide());
    }
    let a = if x.coeff.is_zero() {
        Int::ZERO
    } else {
        scaled(Int::from(x.coeff), x.exp)
    };
    let b = isqrt(ONE * ONE - a * a);
    if !cosine {
        return result(x.neg, angle(a, b), 0);
    }
    let c = angle(b, a);
    result(false, if x.neg { PI - c } else { c }, 0)
}

/// Preserve the sign and payload when quieting a diagnostic.
fn quiet(x: Input) -> Output {
    Output::Special(Decoded {
        kind: Kind::Quiet,
        exp: 0,
        neg: x.neg,
        coeff: x.coeff.wrapping_to(),
    })
}

/// A signaling NaN takes precedence over either quiet NaN.
fn diagnostic(x: Input, y: Input) -> Option<Output> {
    if x.kind == Kind::Signaling || (x.kind == Kind::Quiet && y.kind != Kind::Signaling) {
        Some(quiet(x))
    } else if y.kind >= Kind::Quiet {
        Some(quiet(y))
    } else {
        None
    }
}

/// Circle constant at working precision.
pub(crate) fn pi() -> Output {
    result(false, PI, 0)
}

/// Euler's number at working precision.
pub(crate) fn e() -> Output {
    result(false, E, 0)
}

/// Square root of a finite fixed-point operand. Interchange types
/// use the width-specific integer square root directly.
pub(crate) fn sqrt(x: Input) -> Output {
    if x.neg && !x.coeff.is_zero() {
        INVALID
    } else {
        Output::Finite(x.wide().sqrt(x.precision))
    }
}

/// A norm is infinite when one operand is infinite, even when the
/// other is a quiet NaN. Signaling diagnostics still take precedence.
pub(crate) fn hypot(x: Input, y: Input) -> Output {
    if (x.kind == Kind::Infinite || y.kind == Kind::Infinite)
        && x.kind != Kind::Signaling
        && y.kind != Kind::Signaling
    {
        return infinity(false);
    }
    if let Some(z) = diagnostic(x, y) {
        return z;
    }
    if x.precision == 77 {
        // Fixed256 inputs always share a scale. Both squares and their
        // sum fit in 512 bits, including two minimum signed integers.
        let m = x.coeff * x.coeff + y.coeff * y.coeff;
        return Output::Finite(Value::new(false, m, 2 * x.exp).sqrt(77));
    }
    let (x, y) = (x.compact(), y.compact());
    Output::Finite(
        Value::product(x, x)
            .sum(Value::product(y, y), false)
            .sqrt(40),
    )
}

/// Natural exponential with explicit handling outside the series range.
pub(crate) fn exp(x: Input) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    if x.kind == Kind::Infinite {
        return if x.neg {
            integer(false, 0)
        } else {
            infinity(false)
        };
    }
    if x.coeff.is_zero() {
        return integer(false, 1);
    }
    if x.wide().adjusted() > 9 {
        return extreme(false, x.neg);
    }
    exponential(false, x.neg, scaled(Int::from(x.coeff), x.exp))
}

/// Check the logarithm's domain before reducing its mantissa.
fn log(x: Input, base10: bool) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    if x.kind == Kind::Finite && x.coeff.is_zero() {
        return infinity(true);
    }
    if x.neg {
        return INVALID;
    }
    if x.kind == Kind::Infinite {
        return infinity(false);
    }
    let (neg, m) = logarithm(x, base10);
    result(neg, m, 0)
}

/// Natural logarithm.
pub(crate) fn ln(x: Input) -> Output {
    log(x, false)
}

/// Base-ten logarithm.
pub(crate) fn log10(x: Input) -> Output {
    log(x, true)
}

/// Sine in radians.
pub(crate) fn sin(x: Input) -> Output {
    trig(Trig::Sin, x)
}

/// Cosine in radians.
pub(crate) fn cos(x: Input) -> Output {
    trig(Trig::Cos, x)
}

/// Tangent in radians.
pub(crate) fn tan(x: Input) -> Output {
    trig(Trig::Tan, x)
}

/// Inverse sine in radians.
pub(crate) fn asin(x: Input) -> Output {
    inverse(x, false)
}

/// Inverse cosine in radians.
pub(crate) fn acos(x: Input) -> Output {
    inverse(x, true)
}

/// Inverse tangent in radians.
pub(crate) fn atan(x: Input) -> Output {
    atan2(
        x,
        Input {
            precision: x.precision,
            ..Input::from(Decoded::finite(false, 1, 0))
        },
    )
}
