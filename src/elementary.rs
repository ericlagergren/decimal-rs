//! Elementary functions on bounded decimal operands.

/// Smaller interchange formats can decide most roundings with two native words.
mod compact;
pub(crate) use compact::{try_sin_cos, try_trig};

/// Precomputed range reduction constants.
pub(crate) mod constants;

/// Relative precision near zeros of the functions.
pub(crate) mod small;

use ruint::aliases::U1024 as Int;

use self::{
    constants::{E, LN2, LN10, ONE, PI, TURNS},
    small::Even,
};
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

impl From<crate::interchange::Fields> for Input {
    fn from(x: crate::interchange::Fields) -> Self {
        Self {
            neg: x.neg,
            kind: x.kind,
            coeff: Wide::from(x.coeff),
            exp: x.exp,
            precision: 77,
        }
    }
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
    /// Only reached beyond the reciprocal table. Keep fixed operands in
    /// their native representation until the large integer multiply.
    #[cfg(feature = "alloc")]
    pub(crate) fn large(self, precision: usize) -> Option<crate::math::Reduced> {
        if self.wide().adjusted() > crate::Bid256::EMAX {
            return None;
        }
        let m = crate::BigUint::from_bytes_le(&self.coeff.to_le_bytes::<64>());
        crate::math::Reduced::new(self.neg, &m, self.exp, precision)
    }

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
pub(crate) enum Trig {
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
    Special(crate::interchange::Fields),
    /// Insufficient reduction digits for a runtime scale.
    Range,
}

/// Decimal places in the fixed-point workspace. Integer products of
/// two scaled significands and the 160-digit reduction window fit in
/// 1024 bits. The decimal exponent stays separate for unbounded shifts.
const PLACES: i64 = 128;

/// A domain error in floating-point arithmetic.
const INVALID: Output = Output::Special(crate::interchange::Fields::special(false, Kind::Quiet));

/// A signed infinity, rejected by fixed-point targets.
const fn infinity(neg: bool) -> Output {
    Output::Special(crate::interchange::Fields::special(neg, Kind::Infinite))
}

/// Return a small integer with exponent zero.
const fn integer(neg: bool, n: u128) -> Output {
    Output::Finite(Decoded::finite(neg, n, 0).wide())
}

/// Transfer up to 153 digits to the rounding step.
fn result(neg: bool, m: Int, e: i64) -> Output {
    if m.is_zero() {
        return integer(neg, 0);
    }
    // A wide coefficient times pi or a logarithm with base near one
    // can use more than 512 bits. Preserve at least 89 significant
    // digits and a sticky bit when transferring it to the rounding step.
    if m.bit_len() > 508 {
        let (q, rem) = m.div_rem(ten(64));
        let mut v = Value::new(neg, Wide::from(q), e - PLACES + 64);
        v.tail = !rem.is_zero();
        return Output::Finite(v);
    }
    let mut v = Value::new(neg, Wide::from(m), e - PLACES);
    v.strip((-v.e).max(0));
    Output::Finite(v)
}

/// Transfer a transcendental result from the fine scale with a sticky bit.
fn sticky(neg: bool, m: Int, e: i64) -> Output {
    Output::Finite(Value {
        tail: true,
        ..Value::new(neg, Wide::from(m), e - small::PLACES)
    })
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
pub(crate) fn log_mantissa(mut m: Int) -> Int {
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

/// Return m * 10^k for the magnitude of a logarithm. Near one use the exact
/// distance, so a later product keeps at least 111 significant digits.
fn logarithm(x: Input, base10: bool) -> (bool, Int, i64) {
    if let Some((below, d)) = small::near_one(x.coeff, x.exp) {
        let ratio = small::growth(small::fixed(d, x.exp), below, true);
        let m = small::mul(small::significand(d), ratio) / ten(small::EXTRA);
        let k = crate::bounded::digits(d) - 1 + x.exp;
        return (below, if base10 { div(m, LN10) } else { m }, k);
    }
    let (neg, m) = decades(x, base10);
    (neg, m, 0)
}

/// Split off the exact decimal exponent before computing the logarithm.
/// This keeps tiny inputs and powers of ten independent of the series scale.
fn decades(x: Input, base10: bool) -> (bool, Int) {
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
    let (z, e) = exp_parts(x);
    if inverse {
        result(neg, div(ONE, z), -e)
    } else {
        result(neg, z, e)
    }
}

/// Positive exponential as a significand and an integer power of ten.
/// Keep the full working scale until any subtraction or reciprocal.
pub(crate) fn exp_parts(x: Int) -> (Int, i64) {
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
    (z, e)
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
    let (negative, log, k) = logarithm(x, false);
    // The significand of the logarithm has 112 to 138 digits, so the
    // product has at most 215. Apply the exponents only afterwards.
    let shift = y.exp + k;
    if shift > 90 {
        return extreme(neg, negative ^ y.neg);
    }
    let product = scaled(log * Int::from(y.coeff), shift - PLACES);
    exponential(neg, negative ^ y.neg, product)
}

/// The stored reciprocal must include the entire reduction window.
pub(crate) const fn can_reduce(x: Input) -> bool {
    x.exp <= TURNS.len() as i64 - reduction_digits(x)
}
/// Wide inputs need more guard digits before multiplication.
const fn reduction_digits(x: Input) -> i64 {
    if x.coeff.bit_len() > 128 { 210 } else { 160 }
}

/// Reduce |x| to a quadrant and a residual in [0, pi/2). Only digits
/// after the decimal point of 10^exp / (2 pi) affect the answer. The
/// coefficient has at most 77 digits, leaving at least 133 places for wide reduction.
fn reduce(x: Input) -> (u8, Int) {
    // A tiny argument already lies in the first octant.
    if x.wide().adjusted() < -1 {
        return (0, scaled(Int::from(x.coeff), x.exp));
    }
    let mut m = Int::ZERO;
    let start = x.exp.max(0) as usize;
    let places = reduction_digits(x);
    let end = (x.exp + places).max(0) as usize;
    for &digit in TURNS.iter().take(end).skip(start) {
        m = m * Int::from(10) + Int::from(digit - b'0');
    }
    from_turns(m, x, places)
}

/// Extend the fixed kernel with a packed reciprocal window when enabled.
pub(crate) fn radians<const EXTENDED: bool>(x: Input) -> Option<(u8, Int)> {
    if can_reduce(x) {
        return Some(reduce(x));
    }
    #[cfg(feature = "alloc")]
    {
        if !EXTENDED {
            return None;
        }
        let m = crate::math::window::fixed(x.exp)?;
        // The leading overlap contributes only whole turns. The modulo
        // operation in from_turns discards them after multiplication.
        Some(from_turns(m, x, 210))
    }
    #[cfg(not(feature = "alloc"))]
    None
}

/// Convert a fractional turn to the quadrant and angle used by the series.
fn from_turns(m: Int, x: Input, places: i64) -> (u8, Int) {
    let unit = ten(places);
    let (q, r) = (m * Int::from(x.coeff) * Int::from(4) % (unit << 2usize)).div_rem(unit);
    // Truncate before multiplying by pi to stay within U1024.
    let (r, unit) = if places == 210 {
        (r / ten(50), ten(160))
    } else {
        (r, unit)
    };
    (q.wrapping_to(), (r * PI) / (unit << 1usize))
}

/// Scratch integer for one longer reduction near an axis.
type Long = ruint::Uint<1152, 18>;

/// A small positive angle a * 10^k in radians, on the regular scale.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Offset {
    /// Significand between 1.5 and 32.
    pub(crate) a: Int,
    /// Decimal exponent.
    pub(crate) k: i64,
    /// Error bound for the significand in units of 10^-128.
    pub(crate) error: Int,
}

impl Offset {
    /// Convert a positive distance of n * 10^e quarter turns.
    fn new(n: Int, e: i64, error: Int) -> Self {
        // The estimate gives 1 <= n / 10^d < 20 for up to 1024 bits.
        let d = (((n.bit_len() - 1) * 1233) >> 12) as i64;
        let shift = PLACES - d;
        // Truncate before multiplying by pi to stay within U1024.
        let m = scaled(n, shift - PLACES);
        let error = scaled(error, shift - PLACES) + Int::ONE;
        Self {
            a: (m * PI / ONE) >> 1usize,
            k: e + d,
            error: (error << 1usize) + Int::ONE,
        }
    }

    /// Sine or tangent. The factor adds at most one unit of error.
    pub(crate) fn odd(self, f: Even) -> Int {
        self.a * f.at(small::square(self.a, self.k)) / small::one()
    }

    /// Whether 1 - cos is below half the spacing under one at p digits.
    pub(crate) const fn invisible(self, p: usize) -> bool {
        self.k + 2 < -(p as i64 / 2)
    }
}

/// Is this reduced angle in [0, pi/2] below 10^-16 from either end?
pub(crate) fn near_axis(a: Int) -> bool {
    a.min((PI >> 1usize).saturating_sub(a)) < ten(PLACES - 16)
}

/// Distance of a radian argument to the nearest multiple of pi/2. An
/// operand of n digits can lie within about 10^-n of an axis, where the
/// regular window leaves too few significant digits. The error is below
/// one unit of the coefficient after 260 digits. The product has at
/// most 338 digits. None means that the stored table is too short.
pub(crate) fn axis_offset(x: Input) -> Option<Offset> {
    const WINDOW: i64 = 260;
    let end = x.exp + WINDOW;
    if end <= 0 || end > TURNS.len() as i64 {
        return None;
    }
    let mut m = Long::ZERO;
    let start = x.exp.max(0) as usize;
    for &digit in TURNS.iter().take(end as usize).skip(start) {
        m = m * Long::from(10) + Long::from(digit - b'0');
    }
    let unit = Long::from(10).pow(Long::from(WINDOW));
    let r = (m * Long::from(x.coeff) * Long::from(4)) % unit;
    let distance = Int::from(r.min(unit - r));
    // Four times the coefficient bounds the omitted digits.
    Some(Offset::new(distance, -WINDOW, Int::from(x.coeff) << 2usize))
}

/// Distance to an axis for an exact fraction of a quarter turn.
pub(crate) fn turn_offset(n: Int) -> Offset {
    Offset::new(n, -PLACES, Int::ZERO)
}

/// Scaled formats take at most 77 digits. Preserve 100 truncated digits
/// and a sticky bit for their existing coefficient and scale rounding.
#[cfg(feature = "alloc")]
fn large_output(pair: &crate::math::Reduced, op: Trig) -> Output {
    let Ok(cx) = crate::Context::new(100) else {
        return Output::Range;
    };
    let v = pair.round(&mut cx.with_rounding(crate::Rounding::Down), op);
    if !v.is_finite() || v.is_zero() {
        return Output::Range;
    }
    let Some(m) = Wide::try_from_le_slice(&v.coefficient().to_bytes_le()) else {
        return Output::Range;
    };
    Output::Finite(Value {
        neg: v.neg,
        m,
        e: v.exp,
        tail: true,
    })
}

/// Simultaneous sine and cosine. Reflect about pi/4 to avoid cancellation
/// at odd multiples of pi/2.
fn trig<const EXTENDED: bool>(op: Trig, x: Input) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    if x.kind == Kind::Infinite {
        return INVALID;
    }
    // A runtime scale can exceed the stored range reduction digits.
    if !x.coeff.is_zero() && !can_reduce(x) {
        #[cfg(feature = "alloc")]
        if EXTENDED && let Some(pair) = x.large(100) {
            return large_output(&pair, op);
        }
        return Output::Range;
    }
    if x.coeff.is_zero() || x.wide().adjusted() < -45 {
        return if op == Trig::Cos {
            integer(false, 1)
        } else {
            Output::Finite(x.wide())
        };
    }
    if is_small(x) && op != Trig::Cos {
        return small_odd(
            x,
            if op == Trig::Sin {
                Even::Sin
            } else {
                Even::Tan
            },
        );
    }
    let (q, a) = reduce(x);
    let (sn, s, cn, mut c) = series(x.neg, q, a);
    if x.precision == 77
        && near_axis(a)
        && let Some(offset) = axis_offset(x)
    {
        // Exactly one component is small. It determines the tangent.
        let sine = s < c;
        match op {
            Trig::Tan if sine => return result(sn ^ cn, offset.odd(Even::Tan), offset.k),
            Trig::Tan => return result(sn ^ cn, div(ONE, offset.odd(Even::Tan)), -offset.k),
            Trig::Sin if sine => return result(sn, offset.odd(Even::Sin), offset.k),
            Trig::Cos if !sine => return result(cn, offset.odd(Even::Sin), offset.k),
            _ => {}
        }
    }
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
pub(crate) fn angle(a: Int, b: Int) -> Int {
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
        if x.precision == 77 && !x.neg && (-45..-16).contains(&v.adjusted()) {
            // Extend the quotient beyond the first correction term.
            let v = Value::long_quotient(y.wide(), x.wide(), 150);
            let t = small::fixed(v.m, v.e);
            let m = small::mul(small::significand(v.m), Even::Atan.at(small::mul(t, t)));
            return sticky(y.neg, m, v.adjusted());
        }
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
    if !cosine && is_small(x) {
        return small_odd(x, Even::Asin);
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
    Output::Special(crate::interchange::Fields {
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

/// Align squared 256-bit coefficients at an even exponent. At least
/// 158 leading places keep the integer root and its guard digit explicit.
/// A scale gap never determines the amount of storage used.
fn wide_norm<const N: usize>(args: [Input; N]) -> Output {
    let squares = args.map(|a| Value::new(false, a.coeff * a.coeff, 2 * a.exp));
    let Some(top) = squares
        .iter()
        .filter(|a| !a.m.is_zero())
        .map(|a| a.adjusted())
        .max()
    else {
        return integer(false, 0);
    };
    let e = (top - 157).div_euclid(2) * 2;
    let mut n = Int::ZERO;
    let mut tail = false;
    for a in squares {
        if a.m.is_zero() {
            continue;
        }
        if a.e >= e {
            n += Int::from(a.m) * Int::from(10).pow(Int::from(a.e - e));
        } else {
            let (q, lost, _) = a.cut(e - a.e);
            n += Int::from(q);
            tail |= lost;
        }
    }
    let r = isqrt(n);
    let mut v = Value::new(false, Wide::from(r), e / 2);
    v.tail = tail || r * r != n;
    if !v.tail {
        v.strip(80)
    }
    Output::Finite(v)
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
        if x.exp != y.exp {
            return wide_norm([x, y]);
        }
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
    if is_small(x) {
        // Keep a lower bound for both signs. The quadratic term
        // is positive and can decide a tie of 1 + x.
        let a = small::fixed(x.coeff, x.exp);
        let d = small::mul(a, small::growth(a, x.neg, false));
        let v = if x.neg {
            small::one() - d - Int::ONE
        } else {
            small::one() + d
        };
        return sticky(false, v, 0);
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
    let (neg, m, k) = logarithm(x, base10);
    let mut z = result(neg, m, k);
    // A natural logarithm next to one can look like a tie.
    if let Output::Finite(v) = &mut z {
        v.tail |= k < 0 && !base10;
    }
    z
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
pub(crate) fn sin<const EXTENDED: bool>(x: Input) -> Output {
    trig::<EXTENDED>(Trig::Sin, x)
}

/// Cosine in radians.
pub(crate) fn cos<const EXTENDED: bool>(x: Input) -> Output {
    trig::<EXTENDED>(Trig::Cos, x)
}

/// Tangent in radians.
pub(crate) fn tan<const EXTENDED: bool>(x: Input) -> Output {
    trig::<EXTENDED>(Trig::Tan, x)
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

/// Take the integer cube root after making the exponent a multiple of
/// three. At least 41 digits of root fit in the 512-bit radicand.
pub(crate) fn cbrt(x: Input) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    if x.kind == Kind::Infinite {
        return infinity(x.neg);
    }
    let e = x.exp.div_euclid(3);
    if x.coeff.is_zero() {
        return Output::Finite(Decoded::finite(x.neg, 0, e).wide());
    }
    // A 78-digit root including its guard needs up to 234 digits
    // under the radical. Keep the radicand in the series workspace.
    let rem = x.exp.rem_euclid(3);
    let digits = crate::bounded::digits(x.coeff) + rem;
    let shift = x.precision + 1 - (digits + 2) / 3;
    let n = Int::from(x.coeff) * ten(3 * shift + rem);
    let mut q = Int::ONE << n.bit_len().div_ceil(3);
    loop {
        let next = (q + q + n / (q * q)) / Int::from(3);
        if next >= q {
            break;
        }
        q = next;
    }
    let mut v = Value::new(x.neg, Wide::from(q), e - shift);
    v.tail = q * q * q != n;
    if !v.tail {
        v.strip(shift);
    }
    Output::Finite(v)
}

/// Reuse integer power handling when the exponent is integral.
pub(crate) fn exp2(x: Input) -> Output {
    let two = Input {
        precision: x.precision,
        ..Decoded::finite(false, 2, 0).into()
    };
    pow(two, x)
}

/// Base two logarithm, evaluated before narrowing the significand.
pub(crate) fn log2(x: Input) -> Output {
    if x.kind != Kind::Finite || x.coeff.is_zero() || x.neg {
        return ln(x);
    }
    let (neg, m, k) = logarithm(x, false);
    result(neg, div(m, LN2), k)
}

/// Below this bound the destination needs relative precision long
/// before the correction itself becomes invisible.
fn is_small(x: Input) -> bool {
    !x.coeff.is_zero() && x.wide().adjusted() < -16
}

/// Multiply a small operand by a factor close to one on the fine scale.
fn small_product(x: Input, factor: Int) -> Output {
    let m = small::mul(small::significand(x.coeff), factor);
    sticky(x.neg, m, x.wide().adjusted())
}

/// Odd function with the given normalized series.
fn small_odd(x: Input, f: Even) -> Output {
    let a = small::fixed(x.coeff, x.exp);
    small_product(x, f.at(small::mul(a, a)))
}

/// exp(x) - 1 or ln(1 + x) for a small operand.
fn small_ratio(x: Input, log: bool) -> Output {
    small_product(x, small::growth(small::fixed(x.coeff, x.exp), x.neg, log))
}

/// Keep the leading nonzero term for tiny x, then perform subtraction
/// before reducing the working precision.
pub(crate) fn exp_m1(x: Input) -> Output {
    if x.kind == Kind::Infinite && x.neg {
        return integer(true, 1);
    }
    if x.kind != Kind::Finite {
        return exp(x);
    }
    if is_small(x) {
        return small_ratio(x, false);
    }
    if x.coeff.is_zero() || x.wide().adjusted() < -45 {
        return Output::Finite(x.wide());
    }
    match exp(x) {
        // Work at the original precision during cancellation. The
        // compact sum kernel would retain only 81 leading places.
        Output::Finite(v) if x.precision == 77 && (-153..=0).contains(&v.e) => {
            let one = crate::bounded::ten((-v.e) as usize);
            let m = if v.m < one { one - v.m } else { v.m - one };
            Output::Finite(Value::new(x.neg, m, v.e))
        }
        Output::Finite(v) => Output::Finite(v.sum(Decoded::finite(true, 1, 0).wide(), false)),
        z => z,
    }
}

/// For x < 0 take the log of the reciprocal, keeping the argument
/// to log_mantissa at least one. The closest input to -1 differs by
/// at least 10^-77, so its reciprocal fits the workspace.
pub(crate) fn ln_1p(x: Input) -> Output {
    if x.kind != Kind::Finite {
        return ln(x);
    }
    if is_small(x) {
        return small_ratio(x, true);
    }
    if x.coeff.is_zero() || x.wide().adjusted() < -45 {
        return Output::Finite(x.wide());
    }
    if x.wide().adjusted() > if x.precision == 77 { 80 } else { 41 } {
        return ln(x);
    }
    let a = scaled(Int::from(x.coeff), x.exp);
    if x.neg {
        if a == ONE {
            return infinity(true);
        }
        if a > ONE {
            return INVALID;
        }
        return result(true, log_mantissa(div(ONE, ONE - a)), 0);
    }
    result(false, log_mantissa(ONE + a), 0)
}

/// Compute sinh or cosh from the exponential and its reciprocal.
/// The reciprocal contributes less than 10^-43 beyond 50, or
/// less than 10^-79 beyond 92 for a full-width coefficient.
fn hyperbolic(x: Input, cosine: bool) -> Output {
    let neg = !cosine && x.neg;
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    if x.kind == Kind::Infinite {
        return infinity(neg);
    }
    if x.coeff.is_zero() || x.wide().adjusted() < -45 {
        return if cosine {
            integer(false, 1)
        } else {
            Output::Finite(x.wide())
        };
    }
    if x.wide().adjusted() > 9 {
        return extreme(neg, false);
    }
    if is_small(x) {
        if cosine {
            let a = small::fixed(x.coeff, x.exp);
            return sticky(false, Even::Cosh.at(small::mul(a, a)), 0);
        }
        return small_odd(x, Even::Sinh);
    }
    let a = scaled(Int::from(x.coeff), x.exp);
    let Output::Finite(v) = exponential(false, false, a) else {
        return INVALID;
    };
    if a > ONE * Int::from(if x.precision == 77 { 92 } else { 50 }) {
        // Multiplying the significand by five and lowering the exponent
        // by one divides by two without losing the low digit.
        return Output::Finite(Value::new(neg, v.m * Wide::from(5), v.e - 1));
    }
    let p = scaled(Int::from(v.m), v.e);
    let q = div(ONE, p);
    result(neg, (if cosine { p + q } else { p - q }) >> 1usize, 0)
}

/// Hyperbolic sine.
pub(crate) fn sinh(x: Input) -> Output {
    hyperbolic(x, false)
}

/// Hyperbolic cosine.
pub(crate) fn cosh(x: Input) -> Output {
    hyperbolic(x, true)
}

/// Use exp(-2|x|) so large arguments cannot overflow.
pub(crate) fn tanh(x: Input) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    if x.kind == Kind::Infinite {
        return integer(x.neg, 1);
    }
    // The exponent of a signed zero can be arbitrarily large.
    if x.coeff.is_zero() || x.wide().adjusted() < -45 {
        return Output::Finite(x.wide());
    }
    if x.wide().adjusted() > 1 {
        return integer(x.neg, 1);
    }
    if is_small(x) {
        return small_odd(x, Even::Tanh);
    }
    let a = scaled(Int::from(x.coeff), x.exp);
    let Output::Finite(v) = exponential(false, true, a + a) else {
        return INVALID;
    };
    let q = scaled(Int::from(v.m), v.e);
    result(x.neg, div(ONE - q, ONE + q), 0)
}

/// Reduce large arguments to log(2|x|). This bounds the square of
/// the scaled argument and avoids materializing extreme exponents.
fn inverse_hyperbolic(x: Input, cosine: bool) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    if cosine && (x.neg || x.magnitude(Decoded::finite(false, 1, 0)).is_lt()) {
        return INVALID;
    }
    if x.kind == Kind::Infinite {
        return infinity(x.neg);
    }
    if x.coeff.is_zero() || x.wide().adjusted() < -45 {
        return Output::Finite(x.wide());
    }
    if is_small(x) {
        return small_odd(x, Even::Asinh);
    }
    if x.wide().adjusted() > 24 {
        // Factor out |x| before squaring. At 77 digits the inverse
        // square can still affect the result even beyond 10^24.
        let log = decades(x, false).1;
        if x.precision < 77 || x.wide().adjusted() > 40 {
            return result(x.neg, log + LN2, 0);
        }
        let inv = div(ONE, scaled(Int::from(x.coeff), x.exp));
        let unit = ONE * ONE;
        let t = if cosine {
            unit - inv * inv
        } else {
            unit + inv * inv
        };
        return result(x.neg, log + log_mantissa(ONE + isqrt(t)), 0);
    }
    let a = scaled(Int::from(x.coeff), x.exp);
    let b = if cosine {
        a * a - ONE * ONE
    } else {
        a * a + ONE * ONE
    };
    result(x.neg, log_mantissa(a + isqrt(b)), 0)
}

/// Inverse hyperbolic sine.
pub(crate) fn asinh(x: Input) -> Output {
    inverse_hyperbolic(x, false)
}

/// Inverse hyperbolic cosine.
pub(crate) fn acosh(x: Input) -> Output {
    inverse_hyperbolic(x, true)
}

/// Inverse hyperbolic tangent from the log of (1+x)/(1-x).
pub(crate) fn atanh(x: Input) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    match x.magnitude(Decoded::finite(false, 1, 0)) {
        core::cmp::Ordering::Greater => return INVALID,
        core::cmp::Ordering::Equal => return infinity(x.neg),
        core::cmp::Ordering::Less => {}
    }
    if x.coeff.is_zero() || x.wide().adjusted() < -45 {
        return Output::Finite(x.wide());
    }
    if is_small(x) {
        return small_odd(x, Even::Atanh);
    }
    let a = scaled(Int::from(x.coeff), x.exp);
    result(x.neg, log_mantissa(div(ONE + a, ONE - a)) >> 1usize, 0)
}

/// Sine and cosine of a reduced angle, retaining both signs. Reflect
/// about pi/4 to avoid cancellation near the quadrant boundaries.
pub(crate) fn series(negative: bool, q: u8, mut a: Int) -> (bool, Int, bool, Int) {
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
    let sn = negative ^ (q >= 2);
    let cn = q == 1 || q == 2;

    (sn, s, cn, c)
}

/// One reduction and one series evaluation supply both results.
pub(crate) fn sin_cos<const EXTENDED: bool>(x: Input) -> (Output, Output) {
    if x.kind == Kind::Finite && !x.coeff.is_zero() && !can_reduce(x) {
        #[cfg(feature = "alloc")]
        if EXTENDED && let Some(pair) = x.large(100) {
            return (
                large_output(&pair, Trig::Sin),
                large_output(&pair, Trig::Cos),
            );
        }
        return (Output::Range, Output::Range);
    }
    if x.kind != Kind::Finite || x.coeff.is_zero() || x.wide().adjusted() < -45 {
        return (sin::<EXTENDED>(x), cos::<EXTENDED>(x));
    }
    let (q, a) = reduce(x);
    if is_small(x) || (x.precision == 77 && near_axis(a)) {
        return (sin::<EXTENDED>(x), cos::<EXTENDED>(x));
    }
    let (sn, s, cn, c) = series(x.neg, q, a);
    (result(sn, s, 0), result(cn, c, 0))
}

/// Work in half-turns so integer and half-integer answers are exact.
fn half_turn(x: Input, cosine: bool) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    if x.kind == Kind::Infinite {
        return INVALID;
    }
    if x.coeff.is_zero() || x.exp >= 0 {
        return if cosine {
            integer(x.exp == 0 && x.coeff.bit(0), 1)
        } else {
            integer(x.neg, 0)
        };
    }
    if x.wide().adjusted() < -45 {
        return if cosine {
            integer(false, 1)
        } else {
            result(x.neg, PI * Int::from(x.coeff), x.exp)
        };
    }
    let twice = scaled(Int::from(x.coeff), x.exp) << 1usize;
    let (n, r) = twice.div_rem(ONE);
    let q = n.wrapping_to::<u8>() & 3;
    if r.is_zero() {
        return if cosine {
            integer(q == 2, u128::from(q % 2 == 0))
        } else {
            integer(x.neg ^ (q == 3), u128::from(q % 2 == 1))
        };
    }
    let (sn, s, cn, c) = series(x.neg, q, mul(r, PI) >> 1usize);
    let distance = r.min(ONE - r);
    if distance < ten(PLACES - 16) && (s < c) != cosine {
        let offset = turn_offset(distance);
        let sign = if cosine { cn } else { sn };
        return result(sign, offset.odd(Even::Sin), offset.k);
    }
    if cosine {
        result(cn, c, 0)
    } else {
        result(sn, s, 0)
    }
}

/// Sine in half-turns.
pub(crate) fn sin_pi(x: Input) -> Output {
    half_turn(x, false)
}

/// Cosine in half-turns.
pub(crate) fn cos_pi(x: Input) -> Output {
    half_turn(x, true)
}

/// A base near one can produce a logarithm as large as 10^49
/// when the argument has a signed runtime scale.
pub(crate) fn log_base(x: Input, b: Input) -> Output {
    if let Some(z) = diagnostic(x, b) {
        return z;
    }
    let one = Decoded::finite(false, 1, 0);
    if b.neg
        || b.kind != Kind::Finite
        || b.coeff.is_zero()
        || b.magnitude(one).is_eq()
        || (x.neg && (x.kind == Kind::Infinite || !x.coeff.is_zero()))
    {
        return INVALID;
    }
    let (bn, den, bk) = logarithm(b, false);
    if x.kind == Kind::Infinite {
        return infinity(bn);
    }
    if x.coeff.is_zero() {
        return infinity(!bn);
    }
    if x.exp == b.exp && x.coeff == b.coeff {
        return integer(false, 1);
    }
    let (xn, num, xk) = logarithm(x, false);
    let quotient = div(num, den);
    result(xn ^ bn, quotient, xk - bk)
}

/// Keep 146 leading places in the aligned sum. A distant positive
/// square still breaks a midpoint tie even when all its digits fall
/// outside the retained window.
pub(crate) fn hypot3(x: Input, y: Input, z: Input) -> Output {
    let args = [x, y, z];
    if let Some(a) = args.iter().find(|a| a.kind == Kind::Signaling) {
        return quiet(*a);
    }
    if args.iter().any(|a| a.kind == Kind::Infinite) {
        return infinity(false);
    }
    if let Some(a) = args.iter().find(|a| a.kind == Kind::Quiet) {
        return quiet(*a);
    }
    if x.precision == 77 {
        if x.exp != y.exp || x.exp != z.exp {
            return wide_norm(args);
        }
        // The three inputs share a scale. Even 3 * 2^510 fits in 512 bits.
        let m = x.coeff * x.coeff + y.coeff * y.coeff + z.coeff * z.coeff;
        return Output::Finite(Value::new(false, m, 2 * x.exp).sqrt(77));
    }
    let squares = args.map(|a| Value::product(a.compact(), a.compact()));
    let Some(top) = squares
        .iter()
        .filter(|a| !a.m.is_zero())
        .map(|a| a.adjusted())
        .max()
    else {
        return integer(false, 0);
    };
    let low = squares.iter().map(|a| a.e).min().unwrap_or(top);
    let e = low.max(top - 145);
    let mut sum = Value::new(false, Wide::ZERO, e);
    for a in squares {
        if a.m.is_zero() {
            continue;
        }
        if a.e >= e {
            sum.m += a.m * crate::bounded::ten((a.e - e) as usize);
        } else {
            let (q, lost, _) = a.cut(e - a.e);
            sum.m += q;
            sum.tail |= lost;
        }
    }
    Output::Finite(sum.sqrt(40))
}
