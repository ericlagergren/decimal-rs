//! Gaussian error functions. Preserve the exponential separately in the tail.
use super::{
    Input, Int, Kind, ONE, Output, PI,
    arith::{by_word, extend, lt, product, quotient, word},
    div, exp_parts, extreme, integer, isqrt, mul, quiet, result, scaled, ten,
};

/// Fixed-point square root of pi at the shared workspace scale.
const ROOT_PI: Int = isqrt(product(PI, ONE));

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

/// Maximum depth used by the reference recurrence.
const fn full_depth(x: Int) -> u64 {
    if lt(x, ONE.wrapping_shl(6)) { 512 } else { 80 }
}

/// Stable Rust cannot call a function pointer in a const fn. Share the
/// continued fraction and specialize just the division of positive integers.
macro_rules! fraction {
    ($a:ident, $levels:expr, $divide:path) => {{
        let mut d = $a;
        const UNIT2: Int = product(ONE, ONE);
        let mut k = $levels;
        let mut numerator = product(UNIT2, word(k));
        while k > 0 {
            d = $a.wrapping_add($divide(numerator, d.wrapping_shl(1)));
            numerator = numerator.wrapping_sub(UNIT2);
            k -= 1;
        }
        d
    }};
}

/// Identical adjacent results certify the full-depth denominator.
/// Share the decision and fallback while statically selecting the divider.
macro_rules! certified {
    ($a:ident, $trial:expr, $evaluate:path) => {{
        if let Some(k) = $trial {
            debug_assert!(k != 0 && k <= full_depth($a));
            let left = $evaluate($a, k - 1);
            if left.const_eq(&$evaluate($a, k)) {
                return left;
            }
        }
        $evaluate($a, full_depth($a))
    }};
}

/// Portable division also supports actual constant evaluation.
const fn const_fraction(a: Int, levels: u64) -> Int {
    fraction!(a, levels, super::arith::tail_quotient)
}

/// Laplace's denominator is x + (1/2)/(x + 1/(x + ...)).
/// For x >= 8 the product of relative contraction bounds through
/// 512 levels is 1 / binomial(640,128).
const fn const_denominator(a: Int) -> Int {
    certified!(a, trial_depth(a), const_fraction)
}

/// The quotient fits in seven limbs. The divisor is at least 16 * ONE.
fn fraction(a: Int, levels: u64) -> Int {
    fraction!(a, levels, runtime_quotient)
}

/// Select the tail divider independently from general workspace division.
#[inline]
fn runtime_quotient(x: Int, y: Int) -> Int {
    if cfg!(target_arch = "aarch64") {
        // k <= 512, so the largest numerator is 512 * 10^256 (< 2^896).
        // Both operands therefore fit in exactly 14 words of storage.
        type Dividend = ruint::Uint<896, 14>;
        Int::from(Dividend::from(x).wrapping_div(Dividend::from(y)))
    } else {
        super::arith::tail_quotient(x, y)
    }
}

/// A shorter adjacent pair can certify the full continued fraction.
/// These are trial depths only. Every mismatch uses the original depth.
const fn trial_depth(a: Int) -> Option<u64> {
    const TEN: Int = product(ONE, word(10));
    const TWELVE: Int = product(ONE, word(12));
    const TWENTY_FOUR: Int = product(ONE, word(24));
    if lt(a, TEN) {
        None
    } else if lt(a, TWELVE) {
        Some(224)
    } else if lt(a, ONE.wrapping_shl(4)) {
        Some(176)
    } else if lt(a, TWENTY_FOUR) {
        Some(136)
    } else if lt(a, ONE.wrapping_shl(5)) {
        Some(96)
    } else if lt(a, ONE.wrapping_shl(6)) {
        Some(80)
    } else {
        None
    }
}

/// Each update is nonincreasing in d, even after integer division.
/// At level k the full denominator is between a and a + floor(k U² / 2a).
/// Applying the same remaining steps puts the final result between the
/// depth k-1 and k results, regardless of the parity of k.
fn runtime_denominator(a: Int) -> Int {
    denominator(a, trial_depth(a))
}

/// Use the full depth if the adjacent denominators differ, even by one unit.
#[inline]
fn denominator(a: Int, trial: Option<u64>) -> Int {
    certified!(a, trial, fraction)
}

/// Share the reduction while returning special values directly. Packing
/// early results into ControlFlow alongside a pair of 1024-bit integers
/// introduced stack copies even for infinity and zero.
macro_rules! gaussian {
    ($input:ident, $complement:ident, $denominator:path) => {{
        let x = $input;
        let complement = $complement;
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
        let a = scaled(extend(x.coeff), x.exp);
        // A saturated result needs neither a square nor a continued fraction.
        const EIGHTEEN: Int = product(ONE, word(18));
        if !direct_tail && adj == 1 && !lt(a, EIGHTEEN) {
            return limit;
        }
        let z = mul(a, a);
        if lt(a, ONE.wrapping_shl(3)) {
            central(x, complement, adj, a, z)
        } else {
            finish(x.neg, complement, z, $denominator(a))
        }
    }};
}

/// Evaluate the Gaussian functions with the runtime divider.
fn gaussian(x: Input, complement: bool) -> Output {
    gaussian!(x, complement, runtime_denominator)
}

/// Evaluate with the portable const divider.
const fn const_gaussian(x: Input, complement: bool) -> Output {
    gaussian!(x, complement, const_denominator)
}

/// Twice the integral of exp(-t²) from zero to x, divided by sqrt(pi).
pub(crate) fn erf(x: Input) -> Output {
    gaussian(x, false)
}

/// Complementary error function without subtracting rounded values.
pub(crate) fn erfc(x: Input) -> Output {
    gaussian(x, true)
}

/// Same recurrence using the const integer divider.
pub(crate) const fn const_erf(x: Input) -> Output {
    const_gaussian(x, false)
}

/// Same recurrence using the const integer divider.
pub(crate) const fn const_erfc(x: Input) -> Output {
    const_gaussian(x, true)
}

/// Evaluate for |x| < 8, retaining tiny arguments before scaling.
const fn central(x: Input, complement: bool, adj: i64, a: Int, z: Int) -> Output {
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
    result(x.neg, mul(mantissa, factor), adj)
}

/// Apply the common exponential factor and restore the sign.
const fn finish(neg: bool, complement: bool, square: Int, d: Int) -> Output {
    let (m, e) = exp_parts(square);
    let m = div(ONE, mul(m, mul(ROOT_PI, d)));
    let e = -e;
    if complement && !neg {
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
        result(neg, ONE.wrapping_sub(y), 0)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Int, ONE, const_denominator, const_fraction, denominator, fraction, full_depth,
        runtime_denominator, trial_depth,
    };

    #[test]
    fn adjacent_depths() {
        for (x, next) in [(10, 224), (12, 176), (16, 136), (24, 96), (32, 80)] {
            let a = Int::from(x) * ONE;
            assert_eq!(trial_depth(a), Some(next));
            assert_eq!(fraction(a, next - 1), fraction(a, next));
            for value in [a - Int::ONE, a, a + Int::ONE] {
                let full = const_fraction(value, full_depth(value));
                assert_eq!(runtime_denominator(value), full);
                assert_eq!(const_denominator(value), full);
            }
        }
        for x in [8, 9, 64, 99999] {
            let a = Int::from(x) * ONE;
            assert_eq!(trial_depth(a), None);
            let full = const_fraction(a, full_depth(a));
            assert_eq!(runtime_denominator(a), full);
            assert_eq!(const_denominator(a), full);
        }
    }

    #[test]
    fn disagreeing_pair_uses_full_depth() {
        // Deliberately try two insufficient levels to exercise the fallback.
        let a = Int::from(10) * ONE;
        assert_ne!(fraction(a, 1), fraction(a, 2));
        let full = fraction(a, full_depth(a));
        assert_ne!(full, fraction(a, 1));
        assert_eq!(denominator(a, Some(2)), full);
        const fn forced(a: Int) -> Int {
            certified!(a, Some(2), const_fraction)
        }
        assert_eq!(forced(a), full);
    }
}
