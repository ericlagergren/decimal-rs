//! Gaussian error functions. Preserve the exponential separately in the tail.
use super::{
    Input, Int, Kind, ONE, Output, PI,
    arith::{by_word, extend, lt, product, quotient, word},
    div, exp_parts, extreme, integer, isqrt, mul, quiet, result, scaled, ten,
};

/// Twice the integral of exp(-t²) from zero to x, divided by sqrt(pi).
pub(crate) const fn erf(x: Input) -> Output {
    gaussian(x, false)
}
/// Complementary error function without subtracting rounded values.
pub(crate) const fn erfc(x: Input) -> Output {
    gaussian(x, true)
}

/// Maclaurin series for erf(x)/x on |x| < 8. Split signs because the
/// workspace is unsigned. The absolute sum is below exp(64), leaving
/// room for the next multiplication and the fixed-point denominator.
const fn center(square: Int, root_pi: Int) -> Int {
    let (mut pos, mut neg, mut term) = (ONE, Int::ZERO, ONE);
    let mut n = 0;
    loop {
        n += 1;
        term = by_word(mul(term, square), n);
        let contribution = by_word(term, 2 * n + 1);
        if contribution.const_is_zero() {
            break;
        }
        if n & 1 == 0 {
            pos = pos.wrapping_add(contribution);
        } else {
            neg = neg.wrapping_add(contribution);
        }
    }
    div(pos.wrapping_sub(neg).wrapping_shl(1), root_pi)
}

/// Laplace's continued fraction has denominator
/// x + (1/2)/(x + 1/(x + (3/2)/(x + ...))). For x >= 8 successive
/// relative widths contract by at most k/(128+k) at level k.
/// The 512-level product is 1 / binomial(640,128).
const fn tail(x: Int, square: Int, root_pi: Int) -> (Int, i64) {
    let mut d = x;
    const UNIT2: Int = product(ONE, ONE);
    let mut k = if lt(x, ONE.wrapping_shl(6)) { 512 } else { 80 };
    // 1 <= k <= 512, 8 <= x < 10^5 and x <= d <= x + 32.
    // Thus k*10^256 has 14 limbs and twice the scaled d has seven.
    let mut numerator = product(UNIT2, word(k));
    while k > 0 {
        d = x.wrapping_add(super::arith::tail_quotient(numerator, d.wrapping_shl(1)));
        numerator = numerator.wrapping_sub(UNIT2);
        k -= 1;
    }
    let (m, e) = exp_parts(square);
    (div(ONE, mul(m, mul(root_pi, d))), -e)
}

/// Reduce to a positive argument, preserving signed zero and NaN payloads.
const fn gaussian(x: Input, complement: bool) -> Output {
    if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
        return quiet(x);
    }
    let direct_tail = complement && !x.neg;
    let limit = if complement {
        integer(false, if x.neg { 2 } else { 0 })
    } else {
        integer(x.neg, 1)
    };
    if matches!(x.kind, Kind::Infinite) {
        return limit;
    }
    if x.coeff.const_is_zero() {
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
    const ROOT_PI: Int = isqrt(product(PI, ONE));
    let a = scaled(extend(x.coeff), x.exp);
    let z = mul(a, a);
    if lt(a, ONE.wrapping_shl(3)) {
        let factor = center(z, ROOT_PI);
        if complement {
            let y = mul(a, factor);
            return result(
                false,
                if x.neg {
                    ONE.wrapping_add(y)
                } else {
                    ONE.wrapping_sub(y)
                },
                0,
            );
        }
        // The fixed-point x may be zero for tiny inputs. Normalize the
        // exact operand before multiplying by the regular factor.
        let mantissa = scaled(extend(x.coeff), x.exp - adj);
        return result(x.neg, mul(mantissa, factor), adj);
    }
    if !direct_tail && !lt(a, product(ONE, word(18))) {
        return limit;
    }
    let (m, e) = tail(a, z, ROOT_PI);
    if direct_tail {
        return result(false, m, e);
    }
    let y = if -e > 128 {
        Int::ZERO
    } else {
        quotient(m, ten(-e))
    };
    if complement {
        result(false, ONE.wrapping_add(ONE).wrapping_sub(y), 0)
    } else {
        result(x.neg, ONE.wrapping_sub(y), 0)
    }
}
