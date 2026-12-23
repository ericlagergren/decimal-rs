//! Real gamma via shifted Stirling expansion and reflection.
use super::{
    INVALID, Input, Int, Kind, LN10, ONE, Output, PI, Value, Wide, div, exponential, extreme,
    infinity, integral, log_mantissa, logarithm, mul, quiet, scaled, series,
    stirling::COEFFICIENTS, ten,
};

/// Compute ln Γ(1+a) as a difference of positive magnitudes. Keep the
/// recurrence product normalized to avoid materializing its entire value.
fn shifted(a: Int) -> (Int, Int) {
    let mut z = ONE + a;
    let mut product = ONE;
    let mut shift = Int::ZERO;
    while z < ONE * Int::from(128) {
        product = mul(product, z);
        if product >= ONE * Int::from(1_000_000u32) {
            product /= Int::from(1_000_000u32);
            shift += LN10 * Int::from(6);
        }
        z += ONE;
    }
    // k=30 gives a first omitted term below 10^-93 for z >= 128.
    let square = mul(z, z);
    let mut corr = Int::ZERO;
    for (n, d) in COEFFICIENTS.into_iter().rev() {
        corr = ONE * Int::from(n) / Int::from(d) - div(corr, square);
    }
    let main = mul(z - (ONE >> 1usize), log_mantissa(z))
        + (log_mantissa(PI + PI) >> 1usize)
        + div(corr, z);
    (main, z + shift + log_mantissa(product))
}

/// -ln(|sin(pi*a)|/pi) and the sign of Γ(-a). Reflect the exact
/// fractional distance before forming the angle, especially near poles.
fn reflection(x: Input, a: Int) -> (Int, bool) {
    if x.wide().adjusted() < -44 {
        return (logarithm(x, false).1, true);
    }
    let (whole, r) = a.div_rem(ONE);
    let f = r.min(ONE - r);
    // For very small distances the relative sinc correction is below 10^-85.
    let mut v = if f < ten(84) {
        f
    } else {
        div(series(false, 0, mul(PI, f)).1, PI)
    };
    let mut shift = Int::ZERO;
    while v < ONE {
        v *= Int::from(10);
        shift += LN10;
    }
    (shift - log_mantissa(v), !whole.bit(0))
}

/// Use the exact factorial while it fits in the common intermediate.
/// For negative nonintegers use Γ(-a) = -π/(sin(πa) Γ(1+a)).
pub(crate) fn gamma(x: Input) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    if x.kind == Kind::Infinite {
        return if x.neg { INVALID } else { infinity(false) };
    }
    if x.coeff.is_zero() {
        return infinity(x.neg);
    }
    if let Some((_, n)) = integral(x) {
        if x.neg {
            return INVALID;
        }
        if let Some(n @ 1..=99) = n {
            let mut p = Wide::ONE;
            for k in 2..n {
                p *= Wide::from(k);
            }
            return Output::Finite(Value::new(false, p, 0));
        }
    }
    if x.wide().adjusted() >= 9 {
        if !x.neg {
            return extreme(false, false);
        }
        // A nonintegral operand of this size has a scale in 1..=67.
        let whole = x.coeff / crate::bounded::ten((-x.exp) as usize);
        return extreme(!whole.bit(0), true);
    }
    let a = scaled(Int::from(x.coeff), x.exp);
    let (mut pos, mut neg) = shifted(a);
    let sign = if x.neg {
        let (extra, sign) = reflection(x, a);
        (pos, neg) = (neg + extra, pos);
        sign
    } else {
        let (negative, log) = logarithm(x, false);
        if negative {
            pos += log;
        } else {
            neg += log;
        }
        false
    };
    if pos >= neg {
        exponential(sign, false, pos - neg)
    } else {
        exponential(sign, true, neg - pos)
    }
}
