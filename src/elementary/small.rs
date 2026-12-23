//! Series for small distances. These retain relative precision where
//! an absolute error in the 128-place workspace would cancel digits.

use super::Int;
use crate::bounded::Wide;

/// Fractional digits of the fine scale. A product of two values below
/// 100 fits in 1024 bits, and one value fits in 512 for rounding.
pub(crate) const PLACES: i64 = 150;

/// Difference from the 128 places of the regular workspace.
pub(crate) const EXTRA: i64 = PLACES - super::PLACES;

/// Bound on the error of either factor below, in units of 10^-150.
/// There are at most ten terms. Each costs <2 units, including the
/// truncated argument, and the omitted tail is below one unit.
pub(crate) const ERROR: u64 = 64;

/// Unit of the fine scale.
pub(crate) fn one() -> Int {
    super::ten(PLACES)
}

/// Convert to the fine scale, truncating a tail below 10^-150.
pub(crate) fn fixed(m: Wide, e: i64) -> Int {
    super::scaled(Int::from(m), e + EXTRA)
}

/// Exact significand of a nonzero coefficient, in [1, 10).
pub(crate) fn significand(m: Wide) -> Int {
    fixed(m, 1 - crate::bounded::digits(m))
}

/// Distance of m * 10^e from one, if it is nonzero and below 10^-16.
/// The coefficient keeps the exponent. The flag marks a value below one.
pub(crate) fn near_one(m: Wide, e: i64) -> Option<(bool, Wide)> {
    if !(-80..0).contains(&e) {
        return None;
    }
    let unit = crate::bounded::ten((-e) as usize);
    let below = m < unit;
    let d = if below { unit - m } else { m - unit };
    (!d.is_zero() && crate::bounded::digits(d) + e <= -16).then_some((below, d))
}

/// Even power series in the argument, normalized to a leading one.
///
/// If the retained terms are exact, both series functions here return a
/// lower bound within one unit of the true value. A nearest rounding can
/// then treat the result as truncated, even when it looks like a tie.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Even {
    /// cos(x).
    Cos,
    /// cosh(x).
    Cosh,
    /// sin(x)/x.
    Sin,
    /// tan(x)/x.
    Tan,
    /// sinh(x)/x.
    Sinh,
    /// tanh(x)/x.
    Tanh,
    /// asin(x)/x.
    Asin,
    /// asinh(x)/x.
    Asinh,
    /// atan(x)/x.
    Atan,
    /// atanh(x)/x.
    Atanh,
}

impl Even {
    /// Magnitudes of the coefficients after the leading one, and whether
    /// the signs alternate. Four suffice for a square below 10^-32. The
    /// arcsine coefficients also cover a square below 10^-16.
    const fn terms(self) -> (&'static [(u32, u32)], bool) {
        const COS: &[(u32, u32)] = &[(1, 2), (1, 24), (1, 720), (1, 40_320)];
        const SIN: &[(u32, u32)] = &[(1, 6), (1, 120), (1, 5_040), (1, 362_880)];
        const TAN: &[(u32, u32)] = &[(1, 3), (2, 15), (17, 315), (62, 2_835)];
        const ATAN: &[(u32, u32)] = &[(1, 3), (1, 5), (1, 7), (1, 9)];
        const ASIN: &[(u32, u32)] = &[
            (1, 6),
            (3, 40),
            (5, 112),
            (35, 1_152),
            (63, 2_816),
            (231, 13_312),
            (143, 10_240),
            (6_435, 557_056),
            (12_155, 1_245_184),
        ];
        match self {
            Self::Cos => (COS, true),
            Self::Cosh => (COS, false),
            Self::Sin => (SIN, true),
            Self::Sinh => (SIN, false),
            Self::Tan => (TAN, false),
            Self::Tanh => (TAN, true),
            Self::Asin => (ASIN, false),
            Self::Asinh => (ASIN, true),
            Self::Atan => (ATAN, true),
            Self::Atanh => (ATAN, false),
        }
    }

    /// Evaluate at a square given on the fine scale.
    pub(crate) fn at(self, square: Int) -> Int {
        let (terms, alternating) = self.terms();
        let unit = one();
        let (mut power, mut up, mut down) = (unit, unit, Int::ZERO);
        let mut minus = alternating;
        for &(n, d) in terms {
            power = power * square / unit;
            if power.is_zero() {
                break;
            }
            let term = power * Int::from(n) / Int::from(d);
            if minus {
                down += term;
            } else {
                up += term;
            }
            minus ^= alternating;
        }
        // The first omitted term has the sign of the whole tail.
        up - down - Int::from(minus)
    }
}

/// (exp(x)-1)/x or ln(1+x)/x for |x| below 10^-16 on the fine scale.
pub(crate) fn growth(x: Int, neg: bool, log: bool) -> Int {
    let unit = one();
    let (mut power, mut up, mut down) = (unit, unit, Int::ZERO);
    let mut minus = false;
    for k in 2u32.. {
        power = power * x / unit;
        if !log {
            power /= Int::from(k);
        }
        minus ^= log != neg;
        if power.is_zero() {
            break;
        }
        let term = if log { power / Int::from(k) } else { power };
        if minus {
            down += term;
        } else {
            up += term;
        }
    }
    up - down - Int::from(minus)
}

/// Multiply a fine value by a factor and restore the scale.
pub(crate) fn mul(x: Int, factor: Int) -> Int {
    x * factor / one()
}

/// Square of a * 10^e on the fine scale, for a on the regular scale.
pub(crate) fn square(a: Int, e: i64) -> Int {
    let shift = 2 * (super::PLACES - e) - PLACES;
    if shift > 300 {
        Int::ZERO
    } else {
        a * a / super::ten(shift)
    }
}

#[cfg(test)]
mod tests {
    use super::{ERROR, Even, Int, Wide, growth, mul, near_one, one};
    use crate::elementary::ten;

    /// Compose inverse pairs at the largest admitted argument. A wrong
    /// coefficient of any order changes the product far above the bound.
    #[test]
    fn inverse_pairs() {
        let unit = one();
        // x = 0.99 * 10^-16 and its square.
        let x = Int::from(99) * ten(132);
        for (f, g) in [
            (Even::Sin, Even::Asin),
            (Even::Tan, Even::Atan),
            (Even::Sinh, Even::Asinh),
            (Even::Tanh, Even::Atanh),
        ] {
            // g(f(x)) = x, so the two normalized factors cancel.
            let a = f.at(mul(x, x));
            let y = mul(x, a);
            let z = mul(a, g.at(mul(y, y)));
            assert!(z.abs_diff(unit) <= Int::from(4 * ERROR), "{f:?} {z}");
        }
        for neg in [false, true] {
            let a = growth(x, neg, false);
            let z = mul(a, growth(mul(x, a), neg, true));
            assert!(z.abs_diff(unit) <= Int::from(4 * ERROR), "{neg} {z}");
        }
        // cos^2 + sin^2 = 1 and cosh^2 - sinh^2 = 1.
        let q = mul(x, x);
        let sq = |v: Int| mul(v, v);
        let circle = sq(Even::Cos.at(q)) + mul(q, sq(Even::Sin.at(q)));
        let hyperbola = sq(Even::Cosh.at(q)) - mul(q, sq(Even::Sinh.at(q)));
        assert!(circle.abs_diff(unit) <= Int::from(4 * ERROR));
        assert!(hyperbola.abs_diff(unit) <= Int::from(4 * ERROR));
        // asin(2z*sqrt(1-z^2)) = 2 asin(z) checks the long arcsine series.
        let z = ten(141) * Int::from(4);
        let q = mul(z, z);
        let y = mul(q, (unit - q) << 2usize);
        let left = sq(Even::Asin.at(y)) * (unit - q) / unit;
        assert!(left.abs_diff(sq(Even::Asin.at(q))) <= Int::from(8 * ERROR));
    }

    #[test]
    fn unit_distance() {
        let w = |n: u64| Wide::from(n);
        assert_eq!(near_one(w(1), 0), None);
        assert_eq!(near_one(w(10), -1), None);
        assert_eq!(near_one(w(10_000_000_000_000_001), -16), None);
        assert_eq!(
            near_one(w(100_000_000_000_000_001), -17),
            Some((false, w(1)))
        );
        assert_eq!(near_one(w(99_999_999_999_999_999), -17), Some((true, w(1))));
    }
}
