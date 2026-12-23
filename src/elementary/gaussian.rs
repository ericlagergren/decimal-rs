//! Gaussian error functions. Preserve the exponential separately in the tail.
use super::{
    Input, Int, Kind, ONE, Output, PI, div, exp_parts, extreme, integer, isqrt, mul, quiet, result,
    scaled, ten,
};

/// Twice the integral of exp(-t²) from zero to x, divided by sqrt(pi).
pub(crate) fn erf(x: Input) -> Output {
    gaussian(x, false)
}
/// Complementary error function without subtracting rounded values.
pub(crate) fn erfc(x: Input) -> Output {
    gaussian(x, true)
}

/// Maclaurin series for erf(x)/x on |x| < 8. Split signs because the
/// workspace is unsigned. The absolute sum is below exp(64), leaving
/// room for the next multiplication and the fixed-point denominator.
fn center(square: Int, root_pi: Int) -> Int {
    let (mut pos, mut neg, mut term) = (ONE, Int::ZERO, ONE);
    for n in 1u32.. {
        term = mul(term, square) / Int::from(n);
        let contribution = term / Int::from(2 * n + 1);
        if contribution.is_zero() {
            break;
        }
        if n % 2 == 0 {
            pos += contribution;
        } else {
            neg += contribution;
        }
    }
    div((pos - neg) << 1usize, root_pi)
}

/// Laplace's continued fraction has denominator
/// x + (1/2)/(x + 1/(x + (3/2)/(x + ...))). For x >= 8 successive
/// relative widths contract by at most k/(128+k) at level k.
/// The 512-level product is 1 / binomial(640,128).
fn tail(x: Int, square: Int, root_pi: Int) -> (Int, i64) {
    let mut d = x;
    let unit2 = ONE * ONE;
    let levels = if x >= ONE * Int::from(64) { 80u32 } else { 512 };
    for k in (1..=levels).rev() {
        d = x + (unit2 * Int::from(k)) / (d << 1usize);
    }
    let (m, e) = exp_parts(square);
    (div(ONE, mul(m, mul(root_pi, d))), -e)
}

/// Reduce to a positive argument, preserving signed zero and NaN payloads.
fn gaussian(x: Input, complement: bool) -> Output {
    if x.kind >= Kind::Quiet {
        return quiet(x);
    }
    let direct_tail = complement && !x.neg;
    let limit = if complement {
        integer(false, if x.neg { 2 } else { 0 })
    } else {
        integer(x.neg, 1)
    };
    if x.kind == Kind::Infinite {
        return limit;
    }
    if x.coeff.is_zero() {
        return if complement {
            integer(false, 1)
        } else {
            integer(x.neg, 0)
        };
    }
    let adj = x.wide().adjusted();
    if !direct_tail && adj >= 2 {
        return limit;
    }
    if adj >= 5 {
        return extreme(false, true);
    }
    let root_pi = isqrt(PI * ONE);
    let a = scaled(Int::from(x.coeff), x.exp);
    let z = mul(a, a);
    if a < ONE * Int::from(8) {
        let factor = center(z, root_pi);
        if complement {
            let y = mul(a, factor);
            return result(false, if x.neg { ONE + y } else { ONE - y }, 0);
        }
        // The fixed-point x may be zero for tiny inputs. Normalize the
        // exact operand before multiplying by the regular factor.
        let mantissa = scaled(Int::from(x.coeff), x.exp - adj);
        return result(x.neg, mul(mantissa, factor), adj);
    }
    if !direct_tail && a >= ONE * Int::from(18) {
        return limit;
    }
    let (m, e) = tail(a, z, root_pi);
    if direct_tail {
        return result(false, m, e);
    }
    let y = if -e > 128 { Int::ZERO } else { m / ten(-e) };
    if complement {
        result(false, ONE + ONE - y, 0)
    } else {
        result(x.neg, ONE - y, 0)
    }
}
