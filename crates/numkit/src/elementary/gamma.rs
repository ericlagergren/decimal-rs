//! Real gamma via shifted Stirling expansion and reflection.
use super::{
    INVALID, Input, Int, Kind, LN10, ONE, Output, PI, Value, Wide,
    arith::{by_word, div_rem, extend, lt, product as times, word},
    decades, div, exponential, extreme, infinity, integral, log_mantissa, mul, nearer, quiet,
    scaled, series,
    stirling::COEFFICIENTS,
    ten,
};

/// Compute ln Γ(1+a) as a difference of positive magnitudes. Keep the
/// recurrence product normalized to avoid materializing its entire value.
const fn shifted(a: Int) -> (Int, Int) {
    let mut z = ONE.wrapping_add(a);
    let mut product = ONE;
    let mut shift = Int::ZERO;
    while lt(z, ONE.wrapping_shl(7)) {
        product = mul(product, z);
        if !lt(product, times(ONE, word(1_000_000))) {
            product = by_word(product, 1_000_000);
            shift = shift.wrapping_add(times(LN10, word(6)));
        }
        z = z.wrapping_add(ONE);
    }
    // k=30 gives a first omitted term below 10^-93 for z >= 128.
    let square = mul(z, z);
    let mut corr = Int::ZERO;
    let mut terms: &[(u128, u64)] = &COEFFICIENTS;
    while let [rest @ .., (n, d)] = terms {
        let n = word(*n as u64).wrapping_add(word((*n >> 64) as u64).wrapping_shl(64));
        corr = by_word(times(ONE, n), *d).wrapping_sub(div(corr, square));
        terms = rest;
    }
    const HALF_LOG_TAU: Int = log_mantissa(PI.wrapping_add(PI)).wrapping_shr(1);
    let main = mul(z.wrapping_sub(ONE.wrapping_shr(1)), log_mantissa(z))
        .wrapping_add(HALF_LOG_TAU)
        .wrapping_add(div(corr, z));
    (
        main,
        z.wrapping_add(shift).wrapping_add(log_mantissa(product)),
    )
}

/// -ln(|sin(pi*a)|/pi) and the sign of Γ(-a). Reflect the exact
/// fractional distance before forming the angle, especially near poles.
const fn reflection(x: Input, a: Int) -> (Int, bool) {
    if x.wide().adjusted() < -44 {
        return (decades(x, false).1, true);
    }
    let (whole, r) = div_rem(a, ONE);
    let f = nearer(r, ONE);
    // For very small distances the relative sinc correction is below 10^-85.
    let mut v = if lt(f, ten(84)) {
        f
    } else {
        div(series(false, 0, mul(PI, f)).1, PI)
    };
    let mut shift = Int::ZERO;
    while lt(v, ONE) {
        v = times(v, word(10));
        shift = shift.wrapping_add(LN10);
    }
    (
        shift.wrapping_sub(log_mantissa(v)),
        whole.as_limbs()[0] & 1 == 0,
    )
}

/// Use the exact factorial while it fits in the common intermediate.
/// For negative nonintegers use Γ(-a) = -π/(sin(πa) Γ(1+a)).
pub(crate) const fn gamma(x: Input) -> Output {
    if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
        return quiet(x);
    }
    if matches!(x.kind, Kind::Infinite) {
        return if x.neg { INVALID } else { infinity(false) };
    }
    if x.coeff.const_is_zero() {
        return infinity(x.neg);
    }
    if let Some((_, n)) = integral(x) {
        if x.neg {
            return INVALID;
        }
        if let Some(n @ 1..=99) = n {
            let mut p = Wide::ONE;
            let mut k = 2;
            while k < n {
                p = crate::bounded::mul_digit(p, k as u64);
                k += 1;
            }
            return Output::Finite(Value::new(false, p, 0));
        }
    }
    if x.wide().adjusted() >= 9 {
        if !x.neg {
            return extreme(false, false);
        }
        // A nonintegral operand of this size has a scale in 1..=67.
        let whole = x.wide().cut(-x.exp).0;
        return extreme(whole.as_limbs()[0] & 1 == 0, true);
    }
    let a = scaled(extend(x.coeff), x.exp);
    let (mut pos, mut neg) = shifted(a);
    let sign = if x.neg {
        let (extra, sign) = reflection(x, a);
        (pos, neg) = (neg.wrapping_add(extra), pos);
        sign
    } else {
        let (negative, log) = decades(x, false);
        if negative {
            pos = pos.wrapping_add(log);
        } else {
            neg = neg.wrapping_add(log);
        }
        false
    };
    if !lt(pos, neg) {
        exponential(sign, false, pos.wrapping_sub(neg))
    } else {
        exponential(sign, true, neg.wrapping_sub(pos))
    }
}
