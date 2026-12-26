//! Elementary functions on bounded decimal operands.
//!
//! The plan module handles special inputs before approximation. The binary
//! kernels carry an error estimate into the destination rounding test.
//! Near a zero, short series preserve relative precision. A rounding mode
//! applied to an approximation alone provides no certified error bound.

pub(crate) mod arith;
/// Smaller interchange formats can decide most roundings with two native words.
mod compact;
mod gamma;
mod gaussian;
mod round;
mod stirling;
pub(crate) use compact::{try_sin_cos, try_trig};
pub(crate) use gamma::gamma;
pub(crate) use gaussian::{const_erf, const_erfc, erf, erfc};

/// Function evaluation with an error bound and a rounding test.
pub(crate) mod approx;
/// Multiword binary fractions and series.
pub(crate) mod kernel;
/// Domain checks before the fast evaluation.
pub(crate) mod plan;
/// Argument reduction tables.
mod tables;

/// Precomputed range reduction constants.
pub(crate) mod constants;

/// Relative precision near zeros of the functions.
pub(crate) mod small;

use ruint::aliases::U1024 as Int;

use self::{
    arith::{div_rem, extend, isqrt, lt, narrow, power, product, quotient, word},
    constants::{E, LN2, LN10, ONE, PI, TURNS},
    small::Even,
};
use crate::{
    Kind, Status,
    bounded::{Value, Wide},
    interchange::Decoded,
    limbs,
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
        x.elementary()
    }
}
impl crate::interchange::Fields {
    /// Preserve the source precision when entering the elementary workspace.
    pub(crate) const fn elementary(self) -> Input {
        let x = self;
        Input {
            neg: x.neg,
            kind: x.kind,
            coeff: x.wide().m,
            exp: x.exp,
            precision: COEFFICIENT,
        }
    }
}
impl From<Decoded> for Input {
    fn from(x: Decoded) -> Self {
        x.elementary()
    }
}
impl Decoded {
    /// Preserve the source precision when entering the elementary workspace.
    pub(crate) const fn elementary(self) -> Input {
        let x = self;
        Input {
            neg: x.neg,
            kind: x.kind,
            exp: x.exp,
            coeff: x.wide().m,
            precision: 40,
        }
    }
}

impl From<Value> for Input {
    fn from(x: Value) -> Self {
        x.elementary()
    }
}
impl Value {
    /// Preserve the source precision when entering the elementary workspace.
    pub(crate) const fn elementary(self) -> Input {
        let x = self;
        Input {
            neg: x.neg,
            kind: Kind::Finite,
            exp: x.e,
            coeff: x.m,
            precision: COEFFICIENT,
        }
    }
}

impl Input {
    /// Decimal exponent of the leading digit of a finite number.
    pub(crate) const fn top(&self) -> i64 {
        crate::bounded::digits(self.coeff) - 1 + self.exp
    }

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

    /// Compare the representation, not only the value.
    pub(crate) const fn same(&self, b: &Self) -> bool {
        self.neg == b.neg && self.exp == b.exp && self.coeff.const_eq(&b.coeff)
    }

    /// Return the exact signed input.
    const fn wide(self) -> Value {
        Value::new(self.neg, self.coeff, self.exp)
    }

    /// Recover the original compact fields on the narrow path.
    const fn compact(self) -> Decoded {
        Decoded {
            neg: self.neg,
            kind: self.kind,
            exp: self.exp,
            coeff: {
                let [a, b, ..] = self.coeff.into_limbs();
                a as u128 | ((b as u128) << 64)
            },
        }
    }

    /// Compare against a positive, nonzero constant without expanding large exponents.
    const fn magnitude(self, rhs: Decoded) -> core::cmp::Ordering {
        if matches!(self.kind, Kind::Infinite) {
            return core::cmp::Ordering::Greater;
        }
        crate::traits::order::magnitude(self.wide(), rhs.wide())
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
    /// Insufficient precision for reduction or rounding.
    Range,
}

/// Decimal places in the fixed-point workspace. Integer products of
/// two scaled significands and the 160-digit reduction window fit in
/// 1024 bits. The decimal exponent stays separate for unbounded shifts.
const PLACES: i64 = 128;

/// Digits of the longest coefficient of any type. Fixed and scaled types
/// store a signed integer of 256 bits, and 2^255 is about 5.8 × 10^76. The
/// longest IEEE format has 70 digits. A number also has at most this many
/// trailing zeros to strip.
const COEFFICIENT: i64 = 77;

/// Digits of the longest exact power. The rounding step takes a coefficient
/// of 512 bits, which holds every number of 154 digits. One digit stays free,
/// so that adding a carry or a small distance cannot overflow. Rounding
/// looks at no more than 78 digits: a coefficient and one for a midpoint.
const LONGEST: i64 = 153;

/// Digits of an exact result that has to fill the precision of its format.
/// Any length above the 78 that rounding looks at gives the same result, and
/// up to 154 fit. This one leaves a margin on both sides.
const FILLED: i64 = 100;

/// Bound on the exponent of a power, about 10^12. Those of the formats end
/// near 1.6 million, and `extreme` uses 10^10. An i64 holds the sum of
/// millions of such exponents, so that later steps cannot overflow.
const FARTHEST: u64 = 1 << 40;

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
const fn result(neg: bool, m: Int, e: i64) -> Output {
    if m.const_is_zero() {
        return integer(neg, 0);
    }
    // A wide coefficient times pi or a logarithm with base near one
    // can use more than 512 bits. Preserve at least 89 significant
    // digits and a sticky bit when transferring it to the rounding step.
    if m.bit_len() > 508 {
        let (q, rem) = div_rem(m, ten(64));
        let mut v = Value::new(neg, narrow(q), e - PLACES + 64);
        v.tail = !rem.const_is_zero();
        return Output::Finite(v);
    }
    let mut v = Value::new(neg, narrow(m), e - PLACES);
    v.strip(-v.e);
    Output::Finite(v)
}

/// Transfer a transcendental result from the fine scale with a sticky bit.
const fn sticky(neg: bool, m: Int, e: i64) -> Output {
    Output::Finite(Value {
        tail: true,
        ..Value::new(neg, narrow(m), e - small::PLACES)
    })
}

/// Fixed-point product of two magnitudes.
const fn mul(x: Int, y: Int) -> Int {
    arith::rescale(product(x, y))
}

/// Fixed-point ratio with nonzero denominator.
const fn div(x: Int, y: Int) -> Int {
    quotient(product(x, ONE), y)
}

/// Small decimal shift in the series workspace.
#[expect(
    clippy::indexing_slicing,
    reason = "each table index is in 0..=154 by construction"
)]
pub(crate) const fn ten(n: i64) -> Int {
    use crate::bounded::POWERS;
    match n {
        0..=154 => extend(POWERS[n as usize]),
        155..=308 => product(extend(POWERS[154]), extend(POWERS[(n - 154) as usize])),
        _ => power(word(10), n as u32),
    }
}

/// Scale a magnitude whose adjusted exponent is at most 87.
const fn scaled(m: Int, e: i64) -> Int {
    let k = PLACES + e;
    if k >= 0 {
        product(m, ten(k))
    } else if k < -200 {
        Int::ZERO
    } else {
        quotient(m, ten(-k))
    }
}

/// Evaluate log(m) by reducing to [1, 2) and summing the odd
/// powers of (m-1)/(m+1). Each term shrinks by at least a factor of nine.
pub(crate) const fn log_mantissa(mut m: Int) -> Int {
    let mut z = Int::ZERO;
    while !lt(m, ONE.wrapping_add(ONE)) {
        z = z.wrapping_add(LN2);
        m = m.wrapping_shr(1);
    }
    let mut term = div(m.wrapping_sub(ONE), m.wrapping_add(ONE));
    let square = mul(term, term);
    let mut k = 1u32;
    while !term.const_is_zero() {
        z = z.wrapping_add(arith::by_word(term.wrapping_add(term), k as u64));
        term = mul(term, square);
        k += 2;
    }
    z
}

/// Return m * 10^k for the magnitude of a logarithm. Near one use the exact
/// distance, so a later product keeps at least 111 significant digits.
const fn logarithm(x: Input, base10: bool) -> (bool, Int, i64) {
    if let Some((below, d)) = small::near_one(x.coeff, x.exp) {
        let ratio = small::growth(small::fixed(d, x.exp), below, true);
        let m = quotient(small::mul(small::significand(d), ratio), ten(small::EXTRA));
        let k = crate::bounded::digits(d) - 1 + x.exp;
        return (below, if base10 { div(m, LN10) } else { m }, k);
    }
    let (neg, m) = decades(x, base10);
    (neg, m, 0)
}

/// Split off the exact decimal exponent before computing the logarithm.
/// This keeps tiny inputs and powers of ten independent of the series scale.
const fn decades(x: Input, base10: bool) -> (bool, Int) {
    let d = crate::bounded::digits(x.coeff) - 1;
    let e = x.exp + d;
    let a = product(word(e.unsigned_abs()), if base10 { ONE } else { LN10 });
    let mut b = log_mantissa(scaled(extend(x.coeff), -d));
    if base10 {
        b = div(b, LN10);
    }
    if e < 0 {
        (true, a.wrapping_sub(b))
    } else {
        (false, a.wrapping_add(b))
    }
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
const fn exponential(neg: bool, inverse: bool, x: Int) -> Output {
    if lt(product(ONE, word(6_000_000_000)), x) {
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
pub(crate) const fn exp_parts(x: Int) -> (Int, i64) {
    let (q, r) = div_rem(x, LN10);
    let e = q.as_limbs()[0] as i64;
    let r = r.wrapping_shr(8);
    let mut z = ONE;
    let mut term = ONE;
    let mut k = 1u32;
    while !term.const_is_zero() {
        term = arith::by_word(mul(term, r), k as u64);
        z = z.wrapping_add(term);
        k += 1;
    }
    let mut i = 0;
    while i < 8 {
        z = mul(z, z);
        i += 1;
    }
    (z, e)
}

/// Determine parity without expanding a large exponent. Return a small
/// magnitude too, for exact integer powers and preferred exponents.
const fn integral(y: Input) -> Option<(bool, Option<u32>)> {
    if !matches!(y.kind, Kind::Finite) || y.exp < -76 {
        return None;
    }
    let mut m = y.coeff;
    let mut e = y.exp;
    while e < 0 {
        let (q, r) = crate::bounded::div_small(m, 10);
        if r != 0 {
            return None;
        }
        m = q;
        e += 1;
    }
    let small = if m.bit_len() <= 32 && e <= 9 {
        (m.as_limbs()[0] as u32).checked_mul(10u32.pow(e as u32))
    } else {
        None
    };
    Some((e == 0 && m.as_limbs()[0] & 1 != 0, small))
}

/// Power of a nonzero integer, for a product that fits N limbs.
const fn raise<const N: usize>(m: Wide, n: u32) -> Wide {
    let m = limbs::low_limbs::<N>(m.into_limbs());
    // Start with the leading one bit. There is no final unused square.
    let (mut z, mut bit) = (m, n.ilog2());
    while bit > 0 {
        bit -= 1;
        z = limbs::mul_low(z, z);
        if n >> bit & 1 != 0 {
            z = limbs::mul_low(z, m);
        }
    }
    Wide::from_limbs(limbs::widen(z))
}

/// An exact power of a nonzero integer, if it has at most 153 digits.
const fn exact_power(m: Wide, n: u32) -> Option<Wide> {
    use crate::bounded::greater;
    const LIMIT: Wide = narrow(ten(LONGEST));
    if n == 0 {
        return Some(Wide::ONE);
    }
    // The power is below 2^most and at least 2^least.
    let most = m.bit_len() as u64 * n as u64;
    let least = m.bit_len().saturating_sub(1) as u64 * n as u64;
    if most <= 128 {
        return Some(raise::<2>(m, n));
    }
    if most <= 256 {
        return Some(raise::<4>(m, n));
    }
    if least >= LIMIT.bit_len() as u64 {
        return None;
    }
    let z = if most <= 512 {
        raise::<8>(m, n)
    } else {
        // Each prefix of the exponent is at most n, so that an overflow of a
        // prefix rules out a representable answer.
        let (mut z, mut bit) = (m, n.ilog2());
        while bit > 0 {
            bit -= 1;
            let Some(square) = z.checked_mul(z) else {
                return None;
            };
            z = square;
            if n >> bit & 1 != 0 {
                let Some(product) = z.checked_mul(m) else {
                    return None;
                };
                z = product;
            }
        }
        z
    };
    if greater(LIMIT, z) { Some(z) } else { None }
}

/// Multiply out a power with a small integer exponent. Unlike an
/// approximation, this decides every rounding, including exact results.
/// None if the power could have more digits than an approximation is worth.
#[inline]
pub(crate) const fn small_power(x: &Input, y: &Input, digits: u64) -> Option<Value> {
    // 1234 / 4096 is just above the decimal logarithm of two.
    let bits = x.coeff.bit_len() as u64;
    let [n, ..] = y.coeff.as_limbs();
    // A reciprocal also needs a division, which short formats notice. Their
    // limit is at most the length of a coefficient.
    let digits = if y.neg && digits <= COEFFICIENT as u64 {
        digits / 2
    } else {
        digits
    };
    // See `integer_power` for the limit of 512.
    if y.exp >= 0 && (*n > 512 || bits * *n * 1234 / 4096 > digits) {
        return None;
    }
    multiplied(x, y, digits)
}

/// The rest of [`small_power`].
const fn multiplied(x: &Input, y: &Input, digits: u64) -> Option<Value> {
    if !matches!(x.kind, Kind::Finite) || x.coeff.const_is_zero() {
        return None;
    }
    let Some((odd, Some(n))) = integral(*y) else {
        return None;
    };
    if n == 0 || n > 512 || x.coeff.bit_len() as u64 * n as u64 * 1234 / 4096 > digits {
        return None;
    }
    let Some(m) = exact_power(x.coeff, n) else {
        return None;
    };
    let (neg, e) = (x.neg && odd, x.exp * n as i64);
    Some(if y.neg {
        reciprocal(neg, m, e, x.precision)
    } else {
        Value::new(neg, m, e)
    })
}

/// A power of a finite nonzero operand, with a sticky tail for a reciprocal.
///
/// Fixed scales pad the coefficient with zeros, so that 2 is 2 × 10^30 in
/// `Fixed256<30>`. Drop them first, or a short power looks too long. With no
/// zeros left, the coefficient has a terminating reciprocal only if it is a
/// power of two or five. Invert it before the power, since 0.8^73 has 66
/// digits but 125^73 has 154. Every power with at most 153 digits is then
/// exact, which includes the midpoints of every format.
#[expect(
    clippy::indexing_slicing,
    reason = "at most 99 zeros are restored, within the table"
)]
const fn integer_power(x: &Input, n: u32, invert: bool, neg: bool) -> Option<Value> {
    use crate::bounded::{POWERS, digits};
    let mut v = Value::new(neg, x.coeff, x.exp);
    v.strip(COEFFICIENT);
    let zeros = v.e - x.exp;
    let inverse = if invert { terminating(v.m) } else { None };
    if let Some((m, k)) = inverse {
        (v.m, v.e) = (m, -v.e - k);
    }
    // Two to the 512th has 155 digits, more than an exact power may have, and
    // every other base is larger. One is short to any power.
    if n > 512 && !v.m.const_eq(&Wide::ONE) {
        return None;
    }
    let (Some(m), Some(e)) = (exact_power(v.m, n), v.e.checked_mul(n as i64)) else {
        return None;
    };
    if e.unsigned_abs() > FARTHEST {
        return None;
    }
    v.e = e;
    if invert && inverse.is_none() {
        return Some(reciprocal(neg, m, v.e, x.precision));
    }
    v.m = m;
    // The zeros select the exponent of a floating result.
    let room = FILLED - digits(m);
    if !invert && zeros > 0 && room > 0 {
        let pad = zeros * n as i64;
        let pad = if pad < room { pad } else { room };
        v.m = m.wrapping_mul(POWERS[pad as usize]);
        v.e -= pad;
    }
    Some(v)
}

/// Find a and k with 1 / m = a × 10^-k, for a power of two or five.
const fn terminating(m: Wide) -> Option<(Wide, i64)> {
    let twos = m.bit_len() - 1;
    let (base, k) = if m.const_eq(&Wide::ONE.wrapping_shl(twos)) {
        (5, twos as u32)
    } else {
        let (mut rest, mut fives) = (m, 0);
        while !rest.const_eq(&Wide::ONE) {
            let (q, r) = crate::bounded::div_small(rest, 5);
            if r != 0 {
                return None;
            }
            rest = q;
            fives += 1;
        }
        (2, fives)
    };
    match exact_power(Wide::from_limbs_slice(&[base]), k) {
        Some(a) => Some((a, k as i64)),
        None => None,
    }
}

/// A fractional power that ends, such as 4^1.5 or 32^-0.2.
///
/// Write y as ±a / b in lowest terms. The power is rational only if x is the
/// b-th power of a rational number. This one is again a finite decimal, and
/// its a-th power decides every rounding. Any other power is irrational, so
/// that its approximation can neither be exact nor lie on a midpoint.
const fn fractional_power(x: &Input, y: &Input) -> Option<Value> {
    let Some((a, b)) = ratio(y) else {
        return None;
    };
    // Every exponent in the factorization has to be a multiple of b.
    let (m, twos) = remove(x.coeff, 2, i64::MAX);
    let (m, fives) = remove(m, 5, i64::MAX);
    let (twos, fives) = (twos + x.exp, fives + x.exp);
    if twos % b != 0 || fives % b != 0 {
        return None;
    }
    let Some(root) = exact_root(m, b) else {
        return None;
    };
    let (twos, fives) = (twos / b, fives / b);
    let exp = if twos < fives { twos } else { fives };
    let base = Wide::from_limbs_slice(&[5]);
    let Some(five) = exact_power(base, (fives - exp) as u32) else {
        return None;
    };
    // This is at most the original coefficient.
    let coeff = root.wrapping_mul(five).wrapping_shl((twos - exp) as usize);
    if coeff.const_eq(&Wide::ONE) {
        let exp = if y.neg { -exp } else { exp };
        return match exp.checked_mul(a) {
            Some(e) if e.unsigned_abs() <= FARTHEST => Some(Value::new(false, coeff, e)),
            _ => None,
        };
    }
    // The base of this power is at least two, and `integer_power` explains
    // the limit.
    if a > 512 {
        return None;
    }
    integer_power(&Input { coeff, exp, ..*x }, a as u32, y.neg, false)
}

/// Reject coefficients without a possible run of 16 zeros or nines.
/// Every such run contains a complete block of eight digits aligned
/// from the units end. Inspect two blocks per division. A matching
/// block only admits the coefficient to the exact search below.
const fn possible_run(mut m: Wide, mut len: i64) -> bool {
    const BLOCK: u64 = 100_000_000;
    while len >= 8 {
        let (q, pair) = crate::bounded::div_small(m, BLOCK * BLOCK);
        let (lo, hi) = (pair % BLOCK, pair / BLOCK);
        if lo == 0 || lo == BLOCK - 1 || (len >= 16 && (hi == 0 || hi == BLOCK - 1)) {
            return true;
        }
        m = q;
        len -= 16;
    }
    false
}

/// A power of a base beside a shorter number with an exact power, such as
/// 9.0…01^1.5 or 0.9…9^2.000001.
///
/// Write the base as s (1 + d) for the shorter number s. Then
///
/// x^y = s^y (1 + yd + y(y-1)/2 d² + ...).
///
/// The first two terms can end exactly on a representable number or on a
/// midpoint. The third then decides the rounding. It is about d², or 10^-138
/// for a last digit of decimal256, which the 128 places of the regular
/// workspace do not show. Sum the series itself instead.
const fn power_beside(x: &Input, y: &Input, neg: bool) -> Option<Value> {
    // Digits that have to be 0 or 9 after the shorter number. This puts d
    // below 10^-16, so that the series converges quickly. With fewer such
    // digits, d is large enough for the regular workspace, or s^y is too long
    // to end near a boundary.
    const RUN: i64 = 16;
    let len = crate::bounded::digits(x.coeff);
    if len <= RUN || !possible_run(x.coeff, len) {
        return None;
    }
    let mut next = len;
    while next > RUN {
        let drop = next;
        next -= 1;
        let unit = narrow(ten(drop));
        // At full length the only nonzero candidate is the next decade.
        // If rounding would give zero, the distance fails the run test.
        let (short, base, below) = if drop == len {
            (Wide::ONE, unit, true)
        } else {
            let (low, _, side) = x.wide().cut(drop);
            let below = !matches!(side, core::cmp::Ordering::Less);
            let short = if below {
                low.wrapping_add(Wide::ONE)
            } else {
                low
            };
            (short, short.wrapping_mul(unit), below)
        };
        let d = if below {
            base.wrapping_sub(x.coeff)
        } else {
            x.coeff.wrapping_sub(base)
        };
        let run = drop - crate::bounded::digits(d);
        // A number that ends in zero was already tried without it.
        if short.const_is_zero()
            || d.const_is_zero()
            || run < RUN
            || crate::bounded::last_digit(short) == 0
        {
            continue;
        }
        // A repeating reciprocal, as in 3.0…01^-3, gets all digits that fit.
        // `reciprocal` returns one more than the precision.
        let near = Input {
            coeff: short,
            exp: x.exp + drop,
            precision: LONGEST - 1,
            ..*x
        };
        // `quartic_tail` needs a last term below its 90 places. That holds from
        // 23 zeros or nines on, and 25 leave a margin. The series resolves
        // shorter runs, where this term is above 10^-77 of the first.
        if near.exp == 0
            && short.const_eq(&Wide::ONE)
            && run >= 25
            && let Some(v) = quartic_tail(d, drop, below, y)
        {
            return Some(v);
        }
        if let Some(v) = whole_power(&near, y, neg) {
            return moved(v, d, base, below, y);
        }
    }
    None
}

/// For x = 1 + q and y = -1/4 - 5q/32 the quadratic and cubic terms
/// both cancel. The log of x^y / (1 - q/4) starts with 35q^4/3072.
/// Later coefficients have magnitude below one, so the remainder is
/// bounded by |q|^5 / (1 - |q|). For |q| < 10^-25 the correction is
/// positive and below 10^-100, even when q is negative.
const fn quartic_tail(d: Wide, drop: i64, below: bool, y: &Input) -> Option<Value> {
    if !y.neg || y.top() != -1 {
        return None;
    }
    // Both operands have at most 77 decimal places here. At 90 places
    // even q/4 is exact. Check 32|y| = 8 + 5q before setting the tail.
    let q = product(extend(d), ten(90 - drop));
    let five = product(q, word(5));
    let eight = product(ten(90), word(8));
    let rhs = if below {
        eight.wrapping_sub(five)
    } else {
        eight.wrapping_add(five)
    };
    let lhs = product(extend(y.coeff), product(word(32), ten(90 + y.exp)));
    if !lhs.const_eq(&rhs) {
        return None;
    }
    let step = arith::by_word(q, 4);
    let m = if below {
        ten(90).wrapping_add(step)
    } else {
        ten(90).wrapping_sub(step)
    };
    Some(Value {
        tail: true,
        ..Value::new(false, narrow(m), -90)
    })
}

/// An exact power of a base with few digits, or the first digits of its
/// reciprocal.
const fn whole_power(x: &Input, y: &Input, neg: bool) -> Option<Value> {
    if x.exp == 0 && x.coeff.const_eq(&Wide::ONE) {
        return Some(Value::new(neg, Wide::ONE, 0));
    }
    match integral(*y) {
        Some((_, Some(n))) => integer_power(x, n, y.neg, neg),
        // With an exponent above 2^32, only a power of ten can still be exact,
        // and it is out of range.
        Some((_, None)) => None,
        None => fractional_power(x, y),
    }
}

/// Decimal places of the binomial series.
///
/// An operand of 77 digits differs from one by at least 10^-77. The smallest
/// term that can decide a rounding is a product of two such differences,
/// about 10^-154. Ten more places absorb the rounding errors. The product of
/// two terms below 10^-16 has 298 digits at this scale, and an Int holds 308.
///
/// An exponent y = b + c1 q + c2 q² + ... can cancel all terms up to the first
/// one that does not fit its 77 digits. The rest is smaller than 10^-154 only
/// if c2 = b(b-1)(4b+1)/12 is zero, for b = -1/4. See [`quartic_tail`].
const SERIES: i64 = 165;

/// Divide by 10^n. Nothing is left of any Int at 10^308, where the table of
/// `ten` ends, but a tiny operand can ask for more than a million.
const fn lower(m: Int, n: i64) -> Int {
    if n > 308 {
        Int::ZERO
    } else {
        quotient(m, ten(n))
    }
}

/// The relative error r of 1 + yq as an approximation of (1 + q)^y, or
///
/// (y-1)q/2 + (y-1)(y-2)q²/6 + (y-1)(y-2)(y-3)q³/24 + ...
///
/// so that the power is 1 + yq (1 + r). Take and return magnitudes with
/// [`SERIES`] places, all below 10^-16, and the signs of q and y. The second
/// result tells whether r is negative.
const fn binomial(q: Int, yq: Int, below: bool, reciprocal: bool) -> (Int, bool) {
    let mut sum = Int::ZERO;
    let mut term = Int::ZERO;
    // The first term is larger than the sum of the others and has the sign of
    // r. Track whether the current one has the opposite sign.
    let (mut minus, mut opposite) = (false, false);
    let mut k = 1;
    loop {
        // Each term is the last one times (y-k)q / (k+1). It loses 16 digits
        // or more, so that the eleventh is zero at the latest.
        let kq = product(q, word(k));
        let (factor, negative) = if reciprocal {
            (yq.wrapping_add(kq), !below)
        } else if lt(yq, kq) {
            (kq.wrapping_sub(yq), !below)
        } else {
            (yq.wrapping_sub(kq), below)
        };
        // Do not multiply the first factor by one, or 10^165, which would
        // not fit.
        let m = if k == 1 {
            minus = negative;
            factor
        } else {
            opposite ^= negative;
            quotient(product(term, factor), ten(SERIES))
        };
        k += 1;
        term = arith::by_word(m, k);
        if term.const_is_zero() {
            return (sum, minus);
        }
        sum = if opposite {
            sum.wrapping_sub(term)
        } else {
            sum.wrapping_add(term)
        };
    }
}

/// Multiply v by (1 ± d / base)^y. None unless the quotient and its product
/// with y are below 10^-16.
///
/// A repeating v has a tail, and y is then negative. The result is low by
/// less than two units of its last digit, near 10^-152. This must not take it
/// below a boundary where the first two terms end, so the third has to be
/// larger. They end there only if d makes up for the factors of the base
/// other than 2 and 5, which keeps d away from 10^-77. The smallest third
/// term found is 32 units, for 0.5625…045^-0.5 in `Scaled256`.
///
/// With q for the signed quotient, the result is v + vyq (1 + r). The product
/// vyq is exact up to one division, and only r is approximate.
const fn moved(v: Value, d: Wide, base: Wide, below: bool, y: &Input) -> Option<Value> {
    // Digits of the numerator of vyq, a little below the capacity of an Int.
    // Its factors have at most 153 + 77 + 61, since d is below base / 10^16.
    const NUMERATOR: i64 = 300;
    // Digits of vyq to multiply by r, which has up to 149 at its scale.
    const LEADING: i64 = 150;
    let digits = crate::bounded::digits;
    let width = digits(base);
    let size = digits(d) + digits(y.coeff);
    let length = digits(v.m);
    let room = LONGEST - length;
    // The first sum is an upper bound for the exponent of yq.
    if size + y.exp - width + 1 > -16 || room < 0 {
        return None;
    }
    let base = extend(base);
    let dy = product(extend(d), extend(y.coeff));

    let q = quotient(product(extend(d), ten(SERIES)), base);
    let shift = SERIES + y.exp;
    let yq = if shift < 0 {
        lower(quotient(dy, base), -shift)
    } else {
        quotient(product(dy, ten(shift)), base)
    };
    let (r, minus) = binomial(q, yq, below, y.neg);

    // The base has at most 78 digits, which leaves more than 220 here.
    let zeros = NUMERATOR - length - size;
    let first = quotient(product(product(dy, extend(v.m)), ten(zeros)), base);
    let cut = NUMERATOR - width - LEADING;
    let rest = quotient(product(lower(first, cut), r), ten(SERIES - cut));
    let change = if minus {
        first.wrapping_sub(rest)
    } else {
        first.wrapping_add(rest)
    };
    // Bring both to the scale of a value with as many digits as fit.
    let change = narrow(lower(change, zeros - y.exp - room));
    let m = v.m.wrapping_mul(narrow(ten(room)));
    // The power is irrational or too long, so that a tail always remains.
    Some(Value {
        m: if below ^ y.neg {
            m.wrapping_sub(change).wrapping_sub(Wide::ONE)
        } else {
            m.wrapping_add(change)
        },
        e: v.e - room,
        tail: true,
        ..v
    })
}

/// A finite fraction as a / b in lowest terms with b > 1, ignoring the sign.
///
/// None if b exceeds 2^32. A base with a rational power has exponents that
/// are multiples of b in its factorization, and those of the formats end near
/// 1.6 million. The limit is above that, and small enough for the products
/// here: b has at most 32 decimal places, and 10^32 fits in 128 bits.
const fn ratio(y: &Input) -> Option<(i64, i64)> {
    let mut v = Value::new(false, y.coeff, y.exp);
    v.strip(COEFFICIENT);
    if !matches!(y.kind, Kind::Finite) || v.e >= 0 || v.e < -32 {
        return None;
    }
    let (a, twos) = remove(v.m, 2, -v.e);
    let (a, fives) = remove(a, 5, -v.e);
    let b = 2u128.pow((-v.e - twos) as u32) * 5u128.pow((-v.e - fives) as u32);
    // The numerator has to fit an i64. No power with a longer one is both
    // exact and within the range of a format.
    if b > 1 << 32 || a.bit_len() > 62 {
        return None;
    }
    Some((a.as_limbs()[0] as i64, b as i64))
}

/// Divide out at most `limit` factors and count them.
const fn remove(mut m: Wide, factor: u64, limit: i64) -> (Wide, i64) {
    let mut count = 0;
    while count < limit {
        let (q, r) = crate::bounded::div_small(m, factor);
        if r != 0 {
            break;
        }
        m = q;
        count += 1;
    }
    (m, count)
}

/// The n-th root of a nonzero integer below 2^256 if it is an integer.
const fn exact_root(mut m: Wide, mut n: i64) -> Option<Wide> {
    while n % 2 == 0 && !m.const_eq(&Wide::ONE) {
        let z = narrow(isqrt(extend(m)));
        if !z.wrapping_mul(z).const_eq(&m) {
            return None;
        }
        m = z;
        n /= 2;
    }
    // Only factors of five are left. Find each fifth root bit by bit.
    while n > 1 && !m.const_eq(&Wide::ONE) {
        let mut z = Wide::ZERO;
        let mut bit = m.bit_len().div_ceil(5);
        while bit > 0 {
            bit -= 1;
            let next = z.wrapping_add(Wide::ONE.wrapping_shl(bit));
            if !crate::bounded::greater(raise::<8>(next, 5), m) {
                z = next;
            }
        }
        if !raise::<8>(z, 5).const_eq(&m) {
            return None;
        }
        m = z;
        n /= 5;
    }
    Some(m)
}

/// Extend an exact result with zeros beyond the digits of every format. A
/// fractional power fills the precision, even if fewer digits are enough.
#[expect(
    clippy::indexing_slicing,
    reason = "at most 99 zeros stay within the table"
)]
const fn filled(mut v: Value) -> Value {
    let room = FILLED - crate::bounded::digits(v.m);
    if !v.tail && room > 0 {
        v.m = v.m.wrapping_mul(crate::bounded::POWERS[room as usize]);
        v.e -= room;
    }
    v
}

/// Digits of 1 / (m × 10^e) with a sticky tail.
///
/// A reciprocal can lie exactly on a fixed-scale midpoint. Keep the integer
/// remainder so logarithm error cannot move it to the wrong side, e.g.
/// 2^(-1) at scale zero.
#[expect(
    clippy::indexing_slicing,
    reason = "at most 78 digits and a precision of 76 stay within the table"
)]
const fn reciprocal(neg: bool, m: Wide, e: i64, precision: i64) -> Value {
    let shift = crate::bounded::digits(m) + precision;
    let mut v = if let [a, b, c, d, 0, 0, 0, 0] = m.into_limbs()
        && precision <= 76
    {
        // The quotient is at most 10^76, and the power is in the table.
        let ten = <limbs::Limbs as limbs::Tables<4>>::TEN[shift as usize];
        let z = limbs::divide(ten, [a, b, c, d]);
        let q = Wide::from_limbs(limbs::widen(z.quotient));
        let mut v = Value::new(neg, q, -e - shift);
        v.tail = !limbs::is_zero(&z.rem);
        v
    } else {
        let (q, r) = div_rem(ten(shift), extend(m));
        let mut v = Value::new(neg, narrow(q), -e - shift);
        v.tail = !r.const_is_zero();
        v
    };
    if !v.tail {
        v.strip(shift);
    }
    v
}

/// Bound x^n for a positive number and exponent from one side by a
/// coefficient from 10^18 through 10^19 and its exponent.
const fn power_bound(x: &Input, n: u32, up: bool) -> (u128, i64) {
    const LOW: u128 = 10u128.pow(18);
    /// Normalize a product to 19 digits.
    const fn cut(m: u128, e: i64, up: bool) -> (u128, i64) {
        let (d, k) = if m >= LOW * LOW * 10 {
            (LOW * 10, 19)
        } else {
            (LOW, 18)
        };
        let q = m / d + (up && !m.is_multiple_of(d)) as u128;
        // Rounding up can only reach 10^19, which the next step accepts.
        (q, e + k)
    }
    // Start with the leading 37 digits, so that the first cut leaves 19.
    let k = crate::bounded::digits(x.coeff) - 37;
    let (lead, lost) = if k > 0 {
        let (q, lost, _) = Value::new(false, x.coeff, 0).cut(k);
        (q, lost)
    } else {
        (crate::bounded::scale_256(x.coeff, -k as u32), false)
    };
    let [a, b, ..] = lead.into_limbs();
    let first = cut(limbs::pair([a, b]) + (up && lost) as u128, x.exp + k, up);
    let (mut z, mut bit) = (first, n.ilog2());
    while bit > 0 {
        bit -= 1;
        z = cut(z.0 * z.0, 2 * z.1, up);
        if n >> bit & 1 != 0 {
            z = cut(z.0 * first.0, z.1 + first.1, up);
        }
    }
    z
}

/// Whether |x^y| certainly reaches 10^(top + 1), for an integer exponent.
/// Approximating a number that far out of range is slow.
pub(crate) const fn power_exceeds(x: &Input, y: &Input, top: i64) -> bool {
    if !matches!(x.kind, Kind::Finite) || x.coeff.const_is_zero() {
        return false;
    }
    let Some((_, Some(n))) = integral(*y) else {
        return false;
    };
    // Below 2^31 the exponents of the bound cannot overflow.
    if n == 0 || n > 1 << 31 {
        return false;
    }
    let least = if y.neg {
        // The power is at most 10^(e + 19).
        -power_bound(x, n, true).1 - 19
    } else {
        power_bound(x, n, false).1 + 18
    };
    least > top
}

/// Conditions of a power that its rounded value does not show.
///
/// The General Decimal Arithmetic specification calls every power with a
/// fractional exponent inexact, unless an operand decides it alone.
pub(crate) const fn power_status(x: &Input, y: &Input, z: &Output) -> Status {
    if matches!(x.kind, Kind::Signaling) || matches!(y.kind, Kind::Signaling) {
        return Status::INVALID_OPERATION;
    }
    let zero = matches!(y.kind, Kind::Finite) && y.coeff.const_is_zero();
    if matches!(x.kind, Kind::Quiet) || matches!(y.kind, Kind::Quiet) {
        return Status::EMPTY;
    }
    match z {
        Output::Special(z) if matches!(z.kind, Kind::Quiet) => Status::INVALID_OPERATION,
        Output::Range => Status::INSUFFICIENT_STORAGE,
        Output::Finite(z) if !zero && !z.exact_zero() && integral(*y).is_none() => {
            Status(Status::INEXACT.0 | Status::ROUNDED.0)
        }
        _ => Status::EMPTY,
    }
}

/// Handle exact powers before using exp(y log |x|).
pub(crate) const fn pow(x: Input, y: Input) -> Output {
    if let Some(z) = diagnostic(x, y) {
        return z;
    }
    let zero = matches!(x.kind, Kind::Finite) && x.coeff.const_is_zero();
    if matches!(y.kind, Kind::Finite) && y.coeff.const_is_zero() {
        return if zero { INVALID } else { integer(false, 1) };
    }
    let n = integral(y);
    if x.neg && !zero && n.is_none() {
        return INVALID;
    }
    let neg = x.neg && matches!(n, Some((true, _)));
    if zero || matches!(x.kind, Kind::Infinite) {
        return if zero == y.neg {
            infinity(neg)
        } else {
            integer(neg, 0)
        };
    }
    let order = x.magnitude(Decoded::finite(false, 1, 0));
    if let Some((_, Some(p))) = n
        && let Some(z) = integer_power(&x, p, y.neg, neg)
    {
        return Output::Finite(z);
    }
    if order.is_eq() {
        // Only an integer power of an operand without zeros has none.
        let one = Value::new(neg, Wide::ONE, 0);
        let short = n.is_some() && (y.neg || x.coeff.const_eq(&Wide::ONE));
        return Output::Finite(if short { one } else { filled(one) });
    }
    if matches!(y.kind, Kind::Infinite) {
        return if order.is_gt() ^ y.neg {
            infinity(neg)
        } else {
            integer(neg, 0)
        };
    }
    if !y.neg && y.magnitude(Decoded::finite(false, 5, -1)).is_eq() {
        return Output::Finite(filled(x.wide().sqrt(x.precision)));
    }
    if n.is_none()
        && let Some(z) = fractional_power(&x, &y)
    {
        return Output::Finite(filled(z));
    }
    if let Some(z) = power_beside(&x, &y, neg) {
        return Output::Finite(z);
    }
    // A base other than one differs from it by at least 10^-77, and so does its
    // logarithm. With y at 10^88 or more, the power is beyond 10^±10^10.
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
    let product = scaled(product(log, extend(y.coeff)), shift - PLACES);
    let below = negative ^ y.neg;
    // Rounding looks at 78 digits, so that a power within 10^-90 of one only
    // has to be on the correct side. Below that limit the 128 places keep too
    // few digits of the distance, and none at all in the end. Above it they
    // keep at least 38.
    if lt(product, ten(PLACES - 90)) {
        let one = crate::bounded::POWERS[90];
        let m = if below {
            one.wrapping_sub(Wide::ONE)
        } else {
            one
        };
        let mut v = Value::new(neg, m, -90);
        v.tail = true;
        return Output::Finite(v);
    }
    exponential(neg, below, product)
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
const fn reduce(x: Input) -> (u8, Int) {
    // A tiny argument already lies in the first octant.
    if x.wide().adjusted() < -1 {
        return (0, scaled(extend(x.coeff), x.exp));
    }
    let places = reduction_digits(x);
    from_turns(window(x.exp, places), x, places)
}

/// Read only the digits of 1/(2π) that contribute to the fractional
/// turn. Accumulate in blocks of 19 to keep the const evaluator cheap.
#[expect(
    clippy::indexing_slicing,
    reason = "callers validate the end of the window and i is strictly below it"
)]
const fn window(exp: i64, places: i64) -> Int {
    let mut i = if exp > 0 { exp } else { 0 };
    let end = exp + places;
    let mut m = Int::ZERO;
    while i < end {
        let mut block = 0u64;
        let mut scale = 1u64;
        while i < end && scale < 10_000_000_000_000_000_000 {
            block = block * 10 + (TURNS[i as usize] - b'0') as u64;
            scale *= 10;
            i += 1;
        }
        m = product(m, word(scale)).wrapping_add(word(block));
    }
    m
}

/// Use a precomputed extended window only beyond the short table.
pub(crate) const fn radians(x: Input, large: Option<Int>) -> Option<(u8, Int)> {
    if can_reduce(x) {
        Some(reduce(x))
    } else if let Some(m) = large {
        Some(from_turns(m, x, 210))
    } else {
        None
    }
}

/// Convert a fractional turn to the quadrant and angle used by the series.
const fn from_turns(m: Int, x: Input, places: i64) -> (u8, Int) {
    let unit = ten(places);
    // Discard whole turns by taking the quotient modulo four. This
    // preserves the remainder and avoids a second wide division.
    let (q, r) = div_rem(product(m, extend(x.coeff)).wrapping_shl(2), unit);
    // Truncate before multiplying by pi to stay within U1024.
    let (r, unit) = if places == 210 {
        (quotient(r, ten(50)), ten(160))
    } else {
        (r, unit)
    };
    (
        q.as_limbs()[0] as u8 & 3,
        quotient(product(r, PI), unit.wrapping_shl(1)),
    )
}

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
    const fn new(n: Int, e: i64, error: Int) -> Self {
        // The estimate gives 1 <= n / 10^d < 20 for up to 1024 bits.
        let d = (((n.bit_len() - 1) * 1233) >> 12) as i64;
        let shift = PLACES - d;
        // Truncate before multiplying by pi to stay within U1024.
        let m = scaled(n, shift - PLACES);
        let error = scaled(error, shift - PLACES).wrapping_add(Int::ONE);
        Self {
            a: mul(m, PI).wrapping_shr(1),
            k: e + d,
            error: error.wrapping_shl(1).wrapping_add(Int::ONE),
        }
    }

    /// Sine or tangent. The factor adds at most one unit of error.
    pub(crate) const fn odd(self, f: Even) -> Int {
        small::mul(self.a, f.at(small::square(self.a, self.k)))
    }

    /// Whether 1 - cos is below half the spacing under one at p digits.
    pub(crate) const fn invisible(self, p: usize) -> bool {
        self.k + 2 < -(p as i64 / 2)
    }
}

/// Is this reduced angle in [0, pi/2] below 10^-16 from either end?
pub(crate) const fn near_axis(a: Int) -> bool {
    lt(nearer(a, PI.wrapping_shr(1)), ten(PLACES - 16))
}

/// Distance of a radian argument to the nearest multiple of pi/2. An
/// operand of n digits can lie within about 10^-n of an axis, where the
/// regular window leaves too few significant digits. The error is below
/// one unit of the coefficient after 260 digits. The product has at
/// most 338 digits before modular reduction. None means that the stored table is too short.
pub(crate) const fn axis_offset(x: Input) -> Option<Offset> {
    const WINDOW: i64 = 260;
    let end = x.exp + WINDOW;
    if end <= 0 || end > TURNS.len() as i64 {
        return None;
    }
    // Reduce after each limb of the coefficient. The residue is below
    // 10^260, so even the sum of two 64-bit multiples fits in 1024 bits.
    let m = window(x.exp, WINDOW);
    let unit = ten(WINDOW);
    let [a, b, c, d, ..] = x.coeff.into_limbs();
    let mut r = Int::ZERO;
    let mut limbs: &[u64] = &[d, c, b, a];
    while let [digit, rest @ ..] = limbs {
        r = div_rem(
            r.wrapping_shl(64).wrapping_add(product(m, word(*digit))),
            unit,
        )
        .1;
        limbs = rest;
    }
    r = div_rem(r.wrapping_shl(2), unit).1;
    let distance = nearer(r, unit);
    if distance.const_is_zero() {
        return None;
    }
    Some(Offset::new(
        distance,
        -WINDOW,
        extend(x.coeff).wrapping_shl(2),
    ))
}

/// Distance to the closer endpoint of [0,unit].
pub(crate) const fn nearer(r: Int, unit: Int) -> Int {
    let other = unit.wrapping_sub(r);
    if lt(r, other) { r } else { other }
}

/// Distance to an axis for an exact fraction of a quarter turn.
pub(crate) const fn turn_offset(n: Int) -> Offset {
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
pub(crate) const fn trig(op: Trig, x: Input) -> Output {
    if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
        return quiet(x);
    }
    if matches!(x.kind, Kind::Infinite) {
        return INVALID;
    }
    // A runtime scale can exceed the stored range reduction digits.
    if !x.coeff.const_is_zero() && !can_reduce(x) {
        return Output::Range;
    }
    if x.coeff.const_is_zero() || x.wide().adjusted() < -45 {
        return if matches!(op, Trig::Cos) {
            integer(false, 1)
        } else {
            Output::Finite(x.wide())
        };
    }
    if is_small(x) && !matches!(op, Trig::Cos) {
        return small_odd(
            x,
            if matches!(op, Trig::Sin) {
                Even::Sin
            } else {
                Even::Tan
            },
        );
    }
    let (q, a) = reduce(x);
    let (sn, s, cn, mut c) = series(x.neg, q, a);
    if x.precision == COEFFICIENT
        && near_axis(a)
        && let Some(offset) = axis_offset(x)
    {
        // Exactly one component is small. It determines the tangent.
        let sine = lt(s, c);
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
        Trig::Tan if c.const_is_zero() => infinity(sn ^ cn),
        Trig::Tan => {
            // Normalize the denominator before dividing near a pole.
            let mut e = 0;
            while lt(c, ten(PLACES - 1)) {
                c = product(c, word(10));
                e += 1;
            }
            result(sn ^ cn, div(s, c), e)
        }
    }
}

/// Compute atan(a/b) from nonnegative magnitudes. Taking reciprocals
/// and applying the half-angle identity keeps the series below 1/256.
pub(crate) const fn angle(a: Int, b: Int) -> Int {
    if a.const_is_zero() {
        return Int::ZERO;
    }
    if b.const_is_zero() {
        return PI.wrapping_shr(1);
    }
    let swap = lt(b, a);
    let mut x = if swap { div(b, a) } else { div(a, b) };
    let mut i = 0;
    while i < 8 {
        x = div(
            x,
            ONE.wrapping_add(isqrt(product(ONE, ONE).wrapping_add(product(x, x)))),
        );
        i += 1;
    }
    let mut z = x;
    let square = mul(x, x);
    let mut k = 3u32;
    while !x.const_is_zero() {
        x = mul(x, square);
        let term = arith::by_word(x, k as u64);
        if k & 2 != 0 {
            z = z.wrapping_sub(term);
        } else {
            z = z.wrapping_add(term);
        }
        k += 2;
    }
    z = z.wrapping_shl(8);
    if swap {
        PI.wrapping_shr(1).wrapping_sub(z)
    } else {
        z
    }
}

/// Locate atan(t) relative to the truncated magnitude v = m*u, u = 10^e.
/// For 0 < t < 10^-45 and t/u < 10^86 the correction is less than u:
///
/// `(1 - 10^-90) t³/3 < t³/3 - t⁵/5 < t - atan(t) < t³/3`.
///
/// Thus only the boundary at v can be crossed. Work with magnitudes so
/// the same comparison applies for either sign of y.
const fn tiny_angle(y: Input, x: Input, mut v: Value) -> Output {
    if !v.tail {
        // Restore guard digits stripped by exact division.
        let extra = 85 - crate::bounded::digits(v.m);
        if extra > 0 {
            v.m = crate::bounded::scale_256(v.m, extra as u32);
            v.e -= extra;
        }
    } else {
        // An interior point stays in the same open interval after dropping
        // six guard digits, leaving at least 79 digits for the destination.
        let (head, low) = crate::bounded::div_small(v.m, 1_000_000);
        if low != 0 {
            return Output::Finite(Value {
                m: head,
                e: v.e + 6,
                ..v
            });
        }

        // t = (a/b) 10^h, t-v = (r/b) u. Compare t³/3 to t-v by
        // comparing a³ 10^(3h-e) to 3rb². A nonzero r is at least one.
        let h = y.exp - x.exp;
        let shift = 3 * h - v.e;
        if shift <= -231 {
            return Output::Finite(v); // a³ < 10^231
        }
        let (a, b) = (extend(y.coeff), extend(x.coeff));
        // a 10^(h-e) < b 10^86. The shifted cube is below b³
        // since t³ < u. Both products fit in 1024 bits.
        let r = product(a, ten(h - v.e)).wrapping_sub(product(extend(v.m), b));
        let mut cube = power(a, 3);
        let mut gap = product(product(word(3), r), product(b, b));
        if shift >= 0 {
            cube = product(cube, ten(shift));
        } else if let Some(g) = gap.checked_mul(ten(-shift)) {
            gap = g;
        } else {
            return Output::Finite(v); // gap exceeds any possible cube
        }
        if !lt(gap, cube) {
            return Output::Finite(v);
        }
        if !lt(quotient(cube, ten(90)), cube.wrapping_sub(gap)) {
            // The bounds straddle v. Never guess a rounding direction.
            return Output::Range;
        }
    }
    // The magnitude is strictly between (m-1)*u and m*u.
    v.m = v.m.wrapping_sub(Wide::ONE);
    v.tail = true;
    Output::Finite(v)
}

/// Polar angle with signed axes and infinite arguments. Divide at
/// decimal precision before choosing a fixed scale for a small ratio.
pub(crate) const fn atan2(y: Input, x: Input) -> Output {
    if let Some(z) = diagnostic(y, x) {
        return z;
    }
    let yi = matches!(y.kind, Kind::Infinite);
    let xi = matches!(x.kind, Kind::Infinite);
    let a = if yi && xi {
        PI.wrapping_shr(2)
    } else if xi || (!yi && y.coeff.const_is_zero()) {
        Int::ZERO
    } else if yi || x.coeff.const_is_zero() {
        PI.wrapping_shr(1)
    } else {
        let v = if x.precision == COEFFICIENT {
            Value::guarded_quotient(y.wide(), x.wide(), 84)
        } else {
            Value::quotient(y.compact(), x.compact(), 84)
        };
        if x.precision == COEFFICIENT && !x.neg && v.adjusted() >= -45 && v.adjusted() < -16 {
            // Extend the quotient beyond the first correction term.
            let v = Value::guarded_quotient(y.wide(), x.wide(), 150);
            let t = small::fixed(v.m, v.e);
            let m = small::mul(small::significand(v.m), Even::Atan.at(small::mul(t, t)));
            return sticky(y.neg, m, v.adjusted());
        }
        if v.adjusted() < -45 && !x.neg {
            return tiny_angle(y, x, v);
        }
        if v.adjusted() > if x.precision > 45 { x.precision } else { 45 } {
            PI.wrapping_shr(1)
        } else {
            angle(scaled(extend(v.m), v.e), ONE)
        }
    };
    result(y.neg, if x.neg { PI.wrapping_sub(a) } else { a }, 0)
}

/// Inverse sine and cosine share a right triangle. Subtract the
/// squares before taking the root to preserve accuracy near one.
const fn inverse(x: Input, cosine: bool) -> Output {
    if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
        return quiet(x);
    }
    if x.magnitude(Decoded::finite(false, 1, 0)).is_gt() {
        return INVALID;
    }
    if !cosine && (x.coeff.const_is_zero() || x.wide().adjusted() < -45) {
        return Output::Finite(x.wide());
    }
    if !cosine && is_small(x) {
        return small_odd(x, Even::Asin);
    }
    let a = if x.coeff.const_is_zero() {
        Int::ZERO
    } else {
        scaled(extend(x.coeff), x.exp)
    };
    let b = isqrt(product(ONE, ONE).wrapping_sub(product(a, a)));
    if !cosine {
        return result(x.neg, angle(a, b), 0);
    }
    let c = angle(b, a);
    result(false, if x.neg { PI.wrapping_sub(c) } else { c }, 0)
}

/// Preserve the sign and payload when quieting a diagnostic.
const fn quiet(x: Input) -> Output {
    Output::Special(crate::interchange::Fields {
        kind: Kind::Quiet,
        exp: 0,
        neg: x.neg,
        coeff: {
            let [a, b, c, d, ..] = x.coeff.into_limbs();
            ruint::aliases::U256::from_limbs([a, b, c, d])
        },
    })
}

/// A signaling NaN takes precedence over either quiet NaN.
const fn diagnostic(x: Input, y: Input) -> Option<Output> {
    if matches!(x.kind, Kind::Signaling)
        || (matches!(x.kind, Kind::Quiet) && !matches!(y.kind, Kind::Signaling))
    {
        Some(quiet(x))
    } else if matches!(y.kind, Kind::Quiet | Kind::Signaling) {
        Some(quiet(y))
    } else {
        None
    }
}

/// The generator truncates both irrational constants at 128 decimal
/// places. All retained digits fit in eight limbs. The tail is nonzero.
const fn irrational(m: Int) -> Value {
    let [a, b, c, d, e, f, g, h, ..] = m.into_limbs();
    Value {
        neg: false,
        m: Wide::from_limbs([a, b, c, d, e, f, g, h]),
        e: -PLACES,
        tail: true,
    }
}

/// Circle constant at working precision.
pub(crate) const fn pi() -> Value {
    irrational(PI)
}

/// Euler's number at working precision.
pub(crate) const fn e() -> Value {
    irrational(E)
}

/// Natural exponential with explicit handling outside the series range.
pub(crate) const fn exp(x: Input) -> Output {
    if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
        return quiet(x);
    }
    if matches!(x.kind, Kind::Infinite) {
        return if x.neg {
            integer(false, 0)
        } else {
            infinity(false)
        };
    }
    if x.coeff.const_is_zero() {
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
            small::one().wrapping_sub(d).wrapping_sub(Int::ONE)
        } else {
            small::one().wrapping_add(d)
        };
        return sticky(false, v, 0);
    }
    exponential(false, x.neg, scaled(extend(x.coeff), x.exp))
}

/// Check the logarithm's domain before reducing its mantissa.
const fn log(x: Input, base10: bool) -> Output {
    if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
        return quiet(x);
    }
    if matches!(x.kind, Kind::Finite) && x.coeff.const_is_zero() {
        return infinity(true);
    }
    if x.neg {
        return INVALID;
    }
    if matches!(x.kind, Kind::Infinite) {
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
pub(crate) const fn ln(x: Input) -> Output {
    log(x, false)
}

/// Base-ten logarithm.
pub(crate) const fn log10(x: Input) -> Output {
    log(x, true)
}

/// Runtime scales can require a heap-backed reduction beyond the table.
#[cfg(feature = "alloc")]
pub(crate) fn extended_trig(op: Trig, x: Input) -> Output {
    if matches!(x.kind, Kind::Finite)
        && !x.coeff.const_is_zero()
        && !can_reduce(x)
        && let Some(pair) = x.large(100)
    {
        return large_output(&pair, op);
    }
    trig(op, x)
}

/// Inverse sine in radians.
pub(crate) const fn asin(x: Input) -> Output {
    inverse(x, false)
}

/// Inverse cosine in radians.
pub(crate) const fn acos(x: Input) -> Output {
    inverse(x, true)
}

/// Inverse tangent in radians.
pub(crate) const fn atan(x: Input) -> Output {
    atan2(
        x,
        Input {
            precision: x.precision,
            ..Decoded::finite(false, 1, 0).elementary()
        },
    )
}

/// Reuse integer power handling when the exponent is integral.
pub(crate) const fn exp2(x: Input) -> Output {
    let two = Input {
        precision: x.precision,
        ..Decoded::finite(false, 2, 0).elementary()
    };
    pow(two, x)
}

/// log2(m * 10^e) is an integer precisely when every factor
/// other than two cancels. Strip just the twos and fives of m.
pub(crate) const fn binary_power(mut m: Wide, exp: i64) -> Option<i64> {
    if m.const_is_zero() || exp > 0 || exp < -220 {
        return None;
    }
    let mut fives = 0;
    while fives < -exp {
        let (q, r) = crate::bounded::div_small(m, 5);
        if r != 0 {
            return None;
        }
        m = q;
        fives += 1;
    }
    let twos = m.bit_len() - 1;
    if m.const_eq(&Wide::ONE.wrapping_shl(twos)) {
        Some(twos as i64 + exp)
    } else {
        None
    }
}

/// Base two logarithm, evaluated before narrowing the significand.
pub(crate) const fn log2(x: Input) -> Output {
    if !matches!(x.kind, Kind::Finite) || x.coeff.const_is_zero() || x.neg {
        return ln(x);
    }
    if let Some(k) = binary_power(x.coeff, x.exp) {
        return integer(k < 0, k.unsigned_abs() as u128);
    }
    let (neg, m, k) = logarithm(x, false);
    result(neg, div(m, LN2), k)
}

/// Below this bound the destination needs relative precision long
/// before the correction itself becomes invisible.
const fn is_small(x: Input) -> bool {
    !x.coeff.const_is_zero() && x.wide().adjusted() < -16
}

/// Multiply a small operand by a factor close to one on the fine scale.
const fn small_product(x: Input, factor: Int) -> Output {
    let m = small::mul(small::significand(x.coeff), factor);
    sticky(x.neg, m, x.wide().adjusted())
}

/// Odd function with the given normalized series.
const fn small_odd(x: Input, f: Even) -> Output {
    let a = small::fixed(x.coeff, x.exp);
    small_product(x, f.at(small::mul(a, a)))
}

/// exp(x) - 1 or ln(1 + x) for a small operand.
const fn small_ratio(x: Input, log: bool) -> Output {
    small_product(x, small::growth(small::fixed(x.coeff, x.exp), x.neg, log))
}

/// Keep the leading nonzero term for tiny x, then perform subtraction
/// before reducing the working precision.
pub(crate) const fn exp_m1(x: Input) -> Output {
    if matches!(x.kind, Kind::Infinite) && x.neg {
        return integer(true, 1);
    }
    if !matches!(x.kind, Kind::Finite) {
        return exp(x);
    }
    if is_small(x) {
        return small_ratio(x, false);
    }
    if x.coeff.const_is_zero() || x.wide().adjusted() < -45 {
        return Output::Finite(x.wide());
    }
    match exp(x) {
        // Work at the original precision during cancellation. The
        // compact sum kernel would retain only 81 leading places.
        Output::Finite(v) if x.precision == COEFFICIENT && v.e >= -153 && v.e <= 0 => {
            let one = narrow(ten(-v.e));
            let m = if crate::bounded::greater(one, v.m) {
                one.wrapping_sub(v.m)
            } else {
                v.m.wrapping_sub(one)
            };
            Output::Finite(Value::new(x.neg, m, v.e))
        }
        Output::Finite(v) => Output::Finite(v.sum(Decoded::finite(true, 1, 0).wide(), false)),
        z => z,
    }
}

/// For x < 0 take the log of the reciprocal, keeping the argument
/// to log_mantissa at least one. The closest input to -1 differs by
/// at least 10^-77, so its reciprocal fits the workspace.
pub(crate) const fn ln_1p(x: Input) -> Output {
    if !matches!(x.kind, Kind::Finite) {
        return ln(x);
    }
    if is_small(x) {
        return small_ratio(x, true);
    }
    if x.coeff.const_is_zero() || x.wide().adjusted() < -45 {
        return Output::Finite(x.wide());
    }
    if x.wide().adjusted() > if x.precision == COEFFICIENT { 80 } else { 41 } {
        return ln(x);
    }
    let a = scaled(extend(x.coeff), x.exp);
    if x.neg {
        if a.const_eq(&ONE) {
            return infinity(true);
        }
        if lt(ONE, a) {
            return INVALID;
        }
        return result(true, log_mantissa(div(ONE, ONE.wrapping_sub(a))), 0);
    }
    result(false, log_mantissa(ONE.wrapping_add(a)), 0)
}

/// Compute sinh or cosh from the exponential and its reciprocal.
/// The reciprocal contributes less than 10^-43 beyond 50, or
/// less than 10^-79 beyond 92 for a full-width coefficient.
const fn hyperbolic(x: Input, cosine: bool) -> Output {
    let neg = !cosine && x.neg;
    if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
        return quiet(x);
    }
    if matches!(x.kind, Kind::Infinite) {
        return infinity(neg);
    }
    if x.coeff.const_is_zero() || x.wide().adjusted() < -45 {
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
    let a = scaled(extend(x.coeff), x.exp);
    let Output::Finite(v) = exponential(false, false, a) else {
        return INVALID;
    };
    if lt(
        product(ONE, word(if x.precision == COEFFICIENT { 92 } else { 50 })),
        a,
    ) {
        // Multiplying the significand by five and lowering the exponent
        // by one divides by two without losing the low digit.
        return Output::Finite(Value::new(neg, crate::bounded::mul_digit(v.m, 5), v.e - 1));
    }
    let p = scaled(extend(v.m), v.e);
    let q = div(ONE, p);
    result(
        neg,
        (if cosine {
            p.wrapping_add(q)
        } else {
            p.wrapping_sub(q)
        })
        .wrapping_shr(1),
        0,
    )
}

/// Hyperbolic sine.
pub(crate) const fn sinh(x: Input) -> Output {
    hyperbolic(x, false)
}

/// Hyperbolic cosine.
pub(crate) const fn cosh(x: Input) -> Output {
    hyperbolic(x, true)
}

/// Use exp(-2|x|) so large arguments cannot overflow.
pub(crate) const fn tanh(x: Input) -> Output {
    if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
        return quiet(x);
    }
    if matches!(x.kind, Kind::Infinite) {
        return integer(x.neg, 1);
    }
    // The exponent of a signed zero can be arbitrarily large.
    if x.coeff.const_is_zero() || x.wide().adjusted() < -45 {
        return Output::Finite(x.wide());
    }
    if x.wide().adjusted() > 1 {
        return integer(x.neg, 1);
    }
    if is_small(x) {
        return small_odd(x, Even::Tanh);
    }
    let a = scaled(extend(x.coeff), x.exp);
    let Output::Finite(v) = exponential(false, true, a.wrapping_add(a)) else {
        return INVALID;
    };
    let q = scaled(extend(v.m), v.e);
    result(x.neg, div(ONE.wrapping_sub(q), ONE.wrapping_add(q)), 0)
}

/// Reduce large arguments to log(2|x|). This bounds the square of
/// the scaled argument and avoids materializing extreme exponents.
const fn inverse_hyperbolic(x: Input, cosine: bool) -> Output {
    if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
        return quiet(x);
    }
    if cosine && (x.neg || x.magnitude(Decoded::finite(false, 1, 0)).is_lt()) {
        return INVALID;
    }
    if matches!(x.kind, Kind::Infinite) {
        return infinity(x.neg);
    }
    if x.coeff.const_is_zero() || x.wide().adjusted() < -45 {
        return Output::Finite(x.wide());
    }
    if is_small(x) {
        return small_odd(x, Even::Asinh);
    }
    if x.wide().adjusted() > 24 {
        // Factor out |x| before squaring. At 77 digits the inverse
        // square can still affect the result even beyond 10^24.
        let log = decades(x, false).1;
        if x.precision < COEFFICIENT || x.wide().adjusted() > 40 {
            return result(x.neg, log.wrapping_add(LN2), 0);
        }
        let inv = div(ONE, scaled(extend(x.coeff), x.exp));
        let unit = product(ONE, ONE);
        let t = if cosine {
            unit.wrapping_sub(product(inv, inv))
        } else {
            unit.wrapping_add(product(inv, inv))
        };
        return result(
            x.neg,
            log.wrapping_add(log_mantissa(ONE.wrapping_add(isqrt(t)))),
            0,
        );
    }
    let a = scaled(extend(x.coeff), x.exp);
    let b = if cosine {
        product(a, a).wrapping_sub(product(ONE, ONE))
    } else {
        product(a, a).wrapping_add(product(ONE, ONE))
    };
    result(x.neg, log_mantissa(a.wrapping_add(isqrt(b))), 0)
}

/// Inverse hyperbolic sine.
pub(crate) const fn asinh(x: Input) -> Output {
    inverse_hyperbolic(x, false)
}

/// Inverse hyperbolic cosine.
pub(crate) const fn acosh(x: Input) -> Output {
    inverse_hyperbolic(x, true)
}

/// Inverse hyperbolic tangent from the log of (1+x)/(1-x).
pub(crate) const fn atanh(x: Input) -> Output {
    if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
        return quiet(x);
    }
    match x.magnitude(Decoded::finite(false, 1, 0)) {
        core::cmp::Ordering::Greater => return INVALID,
        core::cmp::Ordering::Equal => return infinity(x.neg),
        core::cmp::Ordering::Less => {}
    }
    if x.coeff.const_is_zero() || x.wide().adjusted() < -45 {
        return Output::Finite(x.wide());
    }
    if is_small(x) {
        return small_odd(x, Even::Atanh);
    }
    let a = scaled(extend(x.coeff), x.exp);
    result(
        x.neg,
        log_mantissa(div(ONE.wrapping_add(a), ONE.wrapping_sub(a))).wrapping_shr(1),
        0,
    )
}

/// Sine and cosine of a reduced angle, retaining both signs. Reflect
/// about pi/4 to avoid cancellation near the quadrant boundaries.
pub(crate) const fn series(negative: bool, q: u8, mut a: Int) -> (bool, Int, bool, Int) {
    let reflect = lt(PI.wrapping_shr(2), a);
    if reflect {
        a = PI.wrapping_shr(1).wrapping_sub(a);
    }
    let square = mul(a, a);
    let (mut s, mut c) = (a, ONE);
    let (mut u, mut v) = (s, c);
    let mut k = 2u32;
    while !u.const_is_zero() || !v.const_is_zero() {
        u = arith::by_word(mul(u, square), (k * (k + 1)) as u64);
        v = arith::by_word(mul(v, square), (k * (k - 1)) as u64);
        if k & 2 != 0 {
            s = s.wrapping_sub(u);
            c = c.wrapping_sub(v);
        } else {
            s = s.wrapping_add(u);
            c = c.wrapping_add(v);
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
pub(crate) const fn sin_cos(x: Input) -> (Output, Output) {
    if matches!(x.kind, Kind::Finite) && !x.coeff.const_is_zero() && !can_reduce(x) {
        return (Output::Range, Output::Range);
    }
    if !matches!(x.kind, Kind::Finite) || x.coeff.const_is_zero() || x.wide().adjusted() < -45 {
        return (trig(Trig::Sin, x), trig(Trig::Cos, x));
    }
    let (q, a) = reduce(x);
    if is_small(x) || (x.precision == COEFFICIENT && near_axis(a)) {
        return (trig(Trig::Sin, x), trig(Trig::Cos, x));
    }
    let (sn, s, cn, c) = series(x.neg, q, a);
    (result(sn, s, 0), result(cn, c, 0))
}

/// Share the large reduction across both components.
#[cfg(feature = "alloc")]
pub(crate) fn extended_sin_cos(x: Input) -> (Output, Output) {
    if matches!(x.kind, Kind::Finite)
        && !x.coeff.const_is_zero()
        && !can_reduce(x)
        && let Some(pair) = x.large(100)
    {
        return (
            large_output(&pair, Trig::Sin),
            large_output(&pair, Trig::Cos),
        );
    }
    sin_cos(x)
}

/// Work in half-turns so integer and half-integer answers are exact.
const fn half_turn(x: Input, cosine: bool) -> Output {
    if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
        return quiet(x);
    }
    if matches!(x.kind, Kind::Infinite) {
        return INVALID;
    }
    if x.coeff.const_is_zero() || x.exp >= 0 {
        return if cosine {
            integer(x.exp == 0 && x.coeff.as_limbs()[0] & 1 != 0, 1)
        } else {
            integer(x.neg, 0)
        };
    }
    if x.wide().adjusted() < -45 {
        return if cosine {
            integer(false, 1)
        } else {
            result(x.neg, product(PI, extend(x.coeff)), x.exp)
        };
    }
    let twice = scaled(extend(x.coeff), x.exp).wrapping_shl(1);
    let (n, r) = div_rem(twice, ONE);
    let q = n.as_limbs()[0] as u8 & 3;
    if r.const_is_zero() {
        return if cosine {
            integer(q == 2, (q & 1 == 0) as u128)
        } else {
            integer(x.neg ^ (q == 3), (q & 1 == 1) as u128)
        };
    }
    let (sn, s, cn, c) = series(x.neg, q, mul(r, PI).wrapping_shr(1));
    let distance = nearer(r, ONE);
    if lt(distance, ten(PLACES - 16)) && lt(s, c) != cosine {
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
pub(crate) const fn sin_pi(x: Input) -> Output {
    half_turn(x, false)
}

/// Cosine in half-turns.
pub(crate) const fn cos_pi(x: Input) -> Output {
    half_turn(x, true)
}

/// A base near one can produce a logarithm as large as 10^49
/// when the argument has a signed runtime scale.
pub(crate) const fn log_base(x: Input, b: Input) -> Output {
    if let Some(z) = diagnostic(x, b) {
        return z;
    }
    let one = Decoded::finite(false, 1, 0);
    if b.neg
        || !matches!(b.kind, Kind::Finite)
        || b.coeff.const_is_zero()
        || b.magnitude(one).is_eq()
        || (x.neg && (matches!(x.kind, Kind::Infinite) || !x.coeff.const_is_zero()))
    {
        return INVALID;
    }
    if matches!(x.kind, Kind::Finite)
        && !x.coeff.const_is_zero()
        && let (Some(n), Some(d)) = (binary_power(x.coeff, x.exp), binary_power(b.coeff, b.exp))
    {
        if n == 0 {
            return integer(false, 0);
        }
        // The domain check already excluded b = 1. Preserve the
        // remainder of a rational log, including exact half ties.
        let num = Decoded::finite(n < 0, n.unsigned_abs() as u128, 0);
        let den = Decoded::finite(d < 0, d.unsigned_abs() as u128, 0);
        return Output::Finite(Value::quotient(num, den, 84));
    }
    let (bn, den, bk) = logarithm(b, false);
    if matches!(x.kind, Kind::Infinite) {
        return infinity(bn);
    }
    if x.coeff.const_is_zero() {
        return infinity(!bn);
    }
    if x.exp == b.exp && x.coeff.const_eq(&b.coeff) {
        return integer(false, 1);
    }
    let (xn, num, xk) = logarithm(x, false);
    let quotient = div(num, den);
    result(xn ^ bn, quotient, xk - bk)
}

#[cfg(test)]
mod power_tests {
    use super::{Int, Value, Wide, exact_power, possible_run, power_bound, reciprocal};
    use crate::bounded::{POWERS, digits};

    // Place exactly 16 zeros or nines at every offset, including runs
    // crossing the 16-digit divisions. The other digits are all 4s or 5s.
    #[test]
    fn runs_at_every_alignment() {
        let mut delta = Wide::ZERO;
        for &unit in POWERS.iter().take(77).skip(17) {
            delta = delta * Wide::from(10) + Wide::from(5);
            let base = unit * Wide::from(2);
            for m in [base + delta, base - delta, unit - delta] {
                assert!(possible_run(m, digits(m)), "{m}");
            }
        }
    }

    // Leading padding in a partial block must not trigger the slow path.
    #[test]
    fn dense_coefficients_skip_the_search() {
        let mut m = Wide::ZERO;
        for len in 1..=77 {
            m = m * Wide::from(10) + Wide::from(3);
            assert!(!possible_run(m, len), "{len}");
        }
        // Eight zeros suffice to pass the filter, but not the exact test.
        let x = Value::new(false, Wide::from(12345678900000000u64), 0).elementary();
        let y = Value::new(false, Wide::from(5), 0).elementary();
        assert!(possible_run(x.coeff, 17));
        assert!(super::power_beside(&x, &y, false).is_none());
    }

    #[test]
    fn exact_power_cutoff() {
        const AT: Option<Wide> = exact_power(POWERS[1], 153);
        const LAST: Option<Wide> = exact_power(Wide::from_limbs_slice(&[2]), 508);
        assert_eq!(AT, None);
        assert_eq!(LAST, Some(Wide::ONE << 508usize));
        assert_eq!(exact_power(Wide::from(2), 509), None);
        assert_eq!(
            exact_power(POWERS[153] - Wide::ONE, 1),
            Some(POWERS[153] - Wide::ONE)
        );
        assert_eq!(exact_power(POWERS[153], 1), None);
        assert_eq!(exact_power(Wide::MAX, 0), Some(Wide::ONE));
    }

    #[test]
    fn exact_power_matches_repeated_products() {
        // Multiplying an accepted prefix by any Wide fits in 1024 bits.
        let limit = Int::from(10).pow(Int::from(153));
        for base in [
            Wide::ZERO,
            Wide::ONE,
            Wide::from(2),
            Wide::from(3),
            Wide::from(9),
            Wide::from(10),
            Wide::from(123456789u64),
            Wide::ONE << 63usize,
            Wide::from(u64::MAX),
            Wide::ONE << 64usize,
            Wide::from(u128::MAX),
            Wide::ONE << 128usize,
            POWERS[76] - Wide::ONE,
            Wide::MAX,
        ] {
            let mut z = Some(Int::ONE);
            for n in 0..=512 {
                assert_eq!(exact_power(base, n).map(Int::from), z, "{base}^{n}");
                z = z.map(|v| v * Int::from(base)).filter(|v| *v < limit);
            }
        }
    }

    /// The bounds enclose every exact power, with at least 15 digits.
    #[test]
    fn power_bound_brackets() {
        let mut bases = std::vec![Wide::from(u64::MAX), Wide::from(u128::MAX), Wide::MAX];
        for &ten in POWERS.iter().take(77) {
            let next = ten * Wide::from(10);
            let third = next / Wide::from(3);
            bases.extend([ten, ten + Wide::ONE, next - Wide::ONE, third]);
        }
        for m in bases {
            for n in 1..=512 {
                let Some(z) = exact_power(m, n) else {
                    break;
                };
                for exp in [0, -3, 40] {
                    let x = Value::new(false, m, exp).elementary();
                    let e = exp * i64::from(n);
                    for up in [false, true] {
                        let (q, k) = power_bound(&x, n, up);
                        assert!((10u128.pow(18)..=10u128.pow(19)).contains(&q));
                        // Compare at the finer exponent, without rounding.
                        let ten = Int::from(10).pow(Int::from((k - e).unsigned_abs()));
                        let (q, z) = if k > e {
                            (Int::from(q) * ten, Int::from(z))
                        } else {
                            (Int::from(q), Int::from(z) * ten)
                        };
                        assert!(if up { q >= z } else { q <= z }, "{m}e{exp}^{n} {up}");
                        let gap = q.abs_diff(z);
                        assert!(gap <= z / Int::from(10u64.pow(15)), "{m}e{exp}^{n} {up}");
                    }
                }
            }
        }
    }

    /// Compare each digit with a division of wider integers.
    #[test]
    fn reciprocals_match_ruint() {
        for &ten in POWERS.iter().take(77) {
            let next = ten * Wide::from(10);
            for m in [ten, next - Wide::ONE, next / Wide::from(8)] {
                for precision in [40, 77] {
                    let v = reciprocal(true, m, 5, precision);
                    let shift = digits(m) + precision;
                    let ten = Int::from(10).pow(Int::from(shift));
                    let (mut q, rem) = ten.div_rem(Int::from(m));
                    let mut e = -5 - shift;
                    while rem.is_zero() && e < -5 && (q % Int::from(10)).is_zero() {
                        q /= Int::from(10);
                        e += 1;
                    }
                    assert_eq!((Int::from(v.m), v.e, v.neg), (q, e, true), "1/{m}");
                    assert_eq!(v.tail, !rem.is_zero());
                }
            }
        }
    }
}
