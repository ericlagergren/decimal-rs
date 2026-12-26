//! Compare the kernel with the general code, which rounds in 512 bits and
//! tries the scales in turn.

use std::vec::Vec;

use super::super::{products::product, scaled::remainder, scaled256::fused_sum};
use crate::{
    Compact64, DotNetDecimal, Rounding, Scaled96, Scaled128, Scaled256,
    bounded::{Value, Wide},
};

const MODES: [Rounding; 6] = [
    Rounding::HalfEven,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Floor,
    Rounding::ZeroFiveUp,
];

/// Signed coefficients around ties, powers of ten and both limits.
fn coefficients(bits: u32) -> Vec<i128> {
    let top = 1u128 << bits.min(126);
    let ten = 10u128.pow(bits.min(126) * 3 / 10);
    let mut all = Vec::new();
    for m in [
        1,
        2,
        3,
        5,
        8,
        25,
        144,
        1000,
        ten / 100 + 5,
        ten / 2,
        ten - 1,
        ten,
        top / 3,
        top - 1,
    ] {
        all.extend([m as i128, -(m as i128)]);
    }
    all
}

macro_rules! matches_general {
    ($($test:ident $t:ident $bits:literal, |$c:ident, $s:ident| $new:expr, |$x:ident| $term:expr, $scales:expr;)+) => {$(
        #[test]
        fn $test() {
            let new = |$c: i128, $s: i32| -> $t { $new };
            let term = |$x: $t| -> Value { $term };
            let (mut hits, mut i) = ([0; 4], 0usize);
            let all = coefficients($bits);
            for &a in &all {
                for &b in &all {
                    for (s, t) in $scales {
                        i += 1;
                        let (x, y) = (new(a, s), new(b, t));
                        let z = new(all[i % all.len()], [s, t, 3, 17][i / 3 % 4]);
                        let mode = MODES[i % 4];
                        let (u, v) = (term(x), term(y));
                        let bits = |z: $t| (z.coefficient(), z.scale(), z.is_sign_negative());
                        if let Some(q) = x.fitted_quotient(y, Some(mode)) {
                            let want = $t::fit(Value::guarded_quotient(u, v, 77), Some(mode));
                            assert_eq!(bits(q), bits(want.unwrap()), "{x} / {y} {mode:?}");
                            hits[0] += 1;
                        }
                        // A square of the scale has an exact root.
                        let square = x.checked_mul(x, Rounding::Down).unwrap();
                        for (hit, x) in [(3, x), (0, square)] {
                            if !x.is_sign_negative() && let Some(q) = x.fitted_root(mode) {
                                let want = $t::fit(term(x).sqrt(77), Some(mode)).unwrap();
                                assert_eq!(bits(q), bits(want), "root of {x} {mode:?}");
                                hits[hit] += 1;
                            }
                        }
                        if let Some(r) = x.fitted_remainder(y) {
                            let want = $t::fit(remainder(u, v).unwrap(), None);
                            assert_eq!(bits(r), bits(want.unwrap()), "{x} % {y}");
                            hits[1] += 1;
                        }
                        if let Some(f) = x.fitted_fma(y, z, mode) {
                            let sum = fused_sum(product(u, v), term(z), false);
                            let want = $t::fit(sum, Some(mode));
                            assert_eq!(bits(f), bits(want.unwrap()), "{x} * {y} + {z} {mode:?}");
                            hits[2] += 1;
                        }
                        let want = $t::fit(product(u, v), Some(mode)).map(bits);
                        assert_eq!(x.checked_mul(y, mode).map(bits), want, "{x} * {y} {mode:?}");
                    }
                }
            }
            // Half of the operands are negative, and have no root.
            assert!(hits.iter().all(|n| *n > i / 3), "{hits:?} of {i}");
        }
    )+};
}
const SCALES: [(i32, i32); 7] = [
    (2, 2),
    (0, 7),
    (19, 1),
    (-5, 12),
    (40, 38),
    (3, -30),
    (90, 60),
];
matches_general! {
    compact64 Compact64 55, |c, s| Compact64::new(c, s).unwrap(), |x| x.fields().wide(), SCALES;
    scaled96 Scaled96 95, |c, s| Scaled96::new(c, s).unwrap(), |x| x.fields().wide(), SCALES;
    scaled128 Scaled128 127, |c, s| Scaled128::new(c, s), |x| x.fields().wide(), SCALES;
    scaled256 Scaled256 255, |c, s| spread(c, s), |x| x.fields(), SCALES;
}

/// Let every fifth coefficient fill four words.
fn spread(c: i128, s: i32) -> Scaled256 {
    if c % 5 != 0 {
        return Scaled256::from_i128(c, s);
    }
    let (low, high) = (c as u64, (c >> 64) as u64);
    Scaled256::new([!low, high, low, high ^ (1 << 62)], s)
}

/// Products of single words skip the general code, up to the limits of a
/// word and of the scale.
#[test]
fn short_products() {
    let word = i64::MAX as i128;
    let edges = [0, 1, 10, 9_999_999_999, word, word + 1, 2 * word + 1];
    let edges = edges.into_iter().flat_map(|c| [c, -c, -c - 1]);
    macro_rules! check {
        ($($t:ident $scales:expr, |$c:ident, $s:ident| $new:expr;)+) => {$(
            let mut hits = 0;
            for a in edges.clone() {
                for b in edges.clone() {
                    for (s, t) in $scales {
                        let new = |$c: i128, $s: i32| -> Option<$t> { $new };
                        let (Some(x), Some(y)) = (new(a, s), new(b, t)) else { continue };
                        let mode = Rounding::HalfEven;
                        let bits = |z: $t| (z.coefficient(), z.scale());
                        let p = product(x.fields().wide(), y.fields().wide());
                        let want = $t::fit(p, Some(mode)).map(bits);
                        assert_eq!(x.checked_mul(y, mode).map(bits), want, "{x} * {y}");
                        let want = $t::fit(p, None).map(bits);
                        assert_eq!(x.checked_mul_exact(y).map(bits), want, "{x} * {y}");
                        hits += 1;
                    }
                }
            }
            assert!(hits > 200, "{hits}");
        )+};
    }
    check! {
        Compact64 [(2, 2), (127, 1), (-128, -1)], |c, s| Compact64::new(c, s).ok();
        Scaled96 [(2, 2), (i32::MAX, 1), (i32::MIN, -1)], |c, s| Scaled96::new(c, s).ok();
        Scaled128 [(2, 2), (i32::MAX, 1), (i32::MIN, -1)], |c, s| Some(Scaled128::new(c, s));
    }
    // Also set only the upper half, below which the word looks short.
    let mut wide = Vec::new();
    for c in edges {
        let [low, high, sign, _] = Scaled256::from_i128(c, 0).raw();
        wide.extend([
            [low, high, sign, sign],
            [low, high, 1, 0],
            [low, high, sign, !0],
        ]);
    }
    for &a in &wide {
        for &b in &wide {
            for (s, t) in [(2, 2), (i32::MAX, 1), (i32::MIN, -1)] {
                let (x, y) = (Scaled256::new(a, s), Scaled256::new(b, t));
                let bits = |z: Scaled256| (z.raw(), z.scale());
                let p = product(x.fields(), y.fields());
                let want = Scaled256::fit(p, Some(Rounding::HalfEven)).map(bits);
                assert_eq!(
                    x.checked_mul(y, Rounding::HalfEven).map(bits),
                    want,
                    "{x} * {y}"
                );
                let want = Scaled256::fit(p, None).map(bits);
                assert_eq!(x.checked_mul_exact(y).map(bits), want, "{x} * {y}");
            }
        }
    }
}

/// The most negative integer has no positive counterpart at any width.
#[test]
fn negative_limit() {
    macro_rules! check {
        ($t:ident, $bits:literal) => {
            let min = $t::new(-1i128 << $bits, 0).unwrap();
            let large = $t::new(1i128 << ($bits - 1), -3).unwrap();
            let one = $t::new(1, 0).unwrap();
            assert_eq!(min.checked_rem(large), Ok(min));
            assert_eq!(min.const_rem(large), Ok(min));
            assert!(min.checked_rem(one).unwrap().is_zero());
            assert_eq!(min.checked_div(one, Rounding::HalfEven), Ok(min));
            assert_eq!(min.checked_mul(one, Rounding::HalfEven), Ok(min));
        };
    }
    check!(Compact64, 55);
    check!(Scaled96, 95);
    let min = Scaled128::new(i128::MIN, 0);
    let large = Scaled128::new(i128::MAX, -3);
    let one = Scaled128::new(1, 0);
    assert_eq!(min.checked_rem(large), Ok(min));
    assert_eq!(min.checked_div(one, Rounding::HalfEven), Ok(min));
    assert_eq!(min.checked_mul(one, Rounding::HalfEven), Ok(min));
    let min = Scaled256::new([0, 0, 0, 1 << 63], 0);
    let large = Scaled256::new([1, 0, 0, 1 << 62], -3);
    let one = Scaled256::new([1, 0, 0, 0], 0);
    assert_eq!(min.checked_rem(large), Ok(min));
    assert_eq!(min.checked_div(one, Rounding::HalfEven), Ok(min));
    assert_eq!(min.checked_mul(one, Rounding::HalfEven), Ok(min));
}

/// The shortened logarithm is exact over its whole range.
#[test]
fn logarithms() {
    use ruint::aliases::U1024;
    for n in 0..=512u32 {
        let two = U1024::from(1) << n as usize;
        let ten = U1024::from(10).pow(U1024::from(super::places(n)));
        assert!(ten <= two && two < ten * U1024::from(10), "{n}");
    }
}

/// The largest sum of two products needs one more bit than one product.
#[test]
fn products_of_the_negative_limit() {
    macro_rules! check {
        ($min:expr, $t:ident, $bits:literal) => {
            let min = $min;
            let z = min.checked_mul_add_mul(min, min, min, Rounding::HalfEven);
            let sum = Value::new(false, Wide::ONE << (2 * $bits + 1), -14);
            assert_eq!(z, $t::fit(sum, Some(Rounding::HalfEven)));
            let z = min.checked_mul_sub_mul(min, min, min, Rounding::HalfEven);
            assert!(z.unwrap().is_zero());
        };
    }
    check!(Compact64::new(-1i128 << 55, 7).unwrap(), Compact64, 55);
    check!(Scaled96::new(-1i128 << 95, 7).unwrap(), Scaled96, 95);
    check!(Scaled128::new(i128::MIN, 7), Scaled128, 127);
    check!(Scaled256::new([0, 0, 0, 1 << 63], 7), Scaled256, 255);
}

/// Results at the limits of the coefficient and of the scale.
#[test]
fn limits() {
    let c = |m, s| Compact64::new(m, s).unwrap();
    let bits = |z: Compact64| (z.coefficient(), z.scale());
    let (max, min) = ((1i128 << 55) - 1, -(1i128 << 55));
    let even = Rounding::HalfEven;
    // Only the negative limit is a power of two. One digit less rounds
    // the original 36028797018963967.5, not the integer above it.
    let half = |m| c(m, 0).checked_mul_add(c(1, 0), c(5 * m.signum(), 1), Rounding::HalfUp);
    assert_eq!(half(max).map(bits), Ok((3_602_879_701_896_397, -1)));
    assert_eq!(half(-max).map(bits), Ok((min, 0)));
    assert_eq!(c(min, 0).checked_mul(c(1, 0), even).map(bits), Ok((min, 0)));
    // The finest scale limits a quotient, and the coarsest a product.
    let z = c(1, 127).checked_div(c(3, 0), even).map(bits);
    assert_eq!(z, Ok((0, 127)));
    let z = c(1, 120).checked_div(c(3, 0), even).map(bits);
    assert_eq!(z, Ok((3_333_333, 127)));
    assert!(c(max, -128).checked_mul(c(10, 0), even).is_err());
    // One more digit of this radicand exceeds 256 bits.
    let z = Scaled128::new(12, 8).try_sqrt_round(Rounding::Up).unwrap();
    let q = 34_641_016_151_377_545_870_548_926_830_117_447_339;
    assert_eq!((z.coefficient(), z.scale()), (q, 41));
    // The negative limit also survives a division, both exactly and when
    // rounding down from -36028797018963968.6 reaches it.
    let div = |a, b, mode| c(a, 0).checked_div(b, mode).map(bits);
    for k in 0..17 {
        let ten = c(10i128.pow(k as u32), k);
        assert_eq!(div(min, ten, Rounding::Up), Ok((min, 0)), "{k}");
        assert_eq!(c(min, 0).checked_div_exact(ten).map(bits), Ok((min, 0)));
    }
    let b = c(9_999_999_999_999_999, 16);
    assert_eq!(div(min + 3, b, Rounding::Down), Ok((min, 0)));
    let z = div(max - 2, b, Rounding::Down);
    assert_eq!(z, Ok((3_602_879_701_896_396, -1)));
    // Aligning the addend takes 34 places, which leaves a sum of 2^122.
    let z = c(-274_576, 26).checked_mul_add(c(1_336_275, 25), c(266, 17), even);
    assert_eq!(z.map(bits), Ok((26_600_000_000_000_000, 31)));
}

/// The negative limit exceeds every positive coefficient by one, so that
/// moving its point keeps all of its digits.
#[test]
fn negative_limit_quotient() {
    let bits = |z: Compact64| (z.coefficient(), z.scale());
    let min = -(1i128 << 55);
    for places in 0..16 {
        for mode in MODES {
            let x = Compact64::new(min, 3).unwrap();
            let ten = Compact64::new(10i128.pow(places), 0).unwrap();
            let want = Ok((min, 3 + places as i32));
            assert_eq!(x.checked_div(ten, mode).map(bits), want);
            assert_eq!(x.checked_div_exact(ten).map(bits), want);
            // Adding one unit in the last place moves the quotient off
            // the limit, so that it needs one digit less.
            let y = Compact64::new(min + 1, 3).unwrap();
            let want = Ok((min + 1, 3 + places as i32));
            assert_eq!(y.checked_div(ten, mode).map(bits), want);
        }
    }
    // The magnitude of the limit is not a result below 2^BITS.
    for neg in [false, true] {
        let z = super::quotient::<Compact64, 1>(neg, [1 << 55], [1], 0, None);
        assert_eq!(z, None);
    }
    let one = Compact64::new(-1, 0).unwrap();
    let x = Compact64::new(min, 0).unwrap();
    assert!(x.checked_div_exact(one).is_err());
    let x = Scaled96::new(-(1 << 95), 18).unwrap();
    let z = x.checked_div(Scaled96::new(10, 18).unwrap(), Rounding::HalfEven);
    assert_eq!(z.map(|z| (z.coefficient(), z.scale())), Ok((-(1 << 95), 1)));
    let x = Scaled128::new(i128::MIN, 0);
    let z = x.checked_div(Scaled128::new(1000, 0), Rounding::HalfEven);
    assert_eq!(z.map(|z| (z.coefficient(), z.scale())), Ok((i128::MIN, 3)));
    let min = Scaled256::MIN.coefficient();
    let ten = Scaled256::from_i128(10, 0);
    let z = Scaled256::new(min, 0).checked_div(ten, Rounding::HalfEven);
    assert_eq!(z.map(|z| (z.coefficient(), z.scale())), Ok((min, 1)));
}

/// Unlike the signed types, .NET strips a rounded quotient as well, and
/// keeps the sign of zero.
#[test]
fn dotnet() {
    let d = |s: &str| s.parse::<DotNetDecimal>().unwrap();
    let mut hits = 0;
    for (i, a) in coefficients(95).into_iter().enumerate() {
        for b in coefficients(95) {
            for (s, t) in [(2, 2), (0, 7), (28, 1), (14, 28), (28, 28)] {
                let new = |c: i128, s| DotNetDecimal::new(c < 0, c.unsigned_abs(), s).unwrap();
                let (x, y, mode) = (new(a, s), new(b, t), MODES[i % 4]);
                let (u, v) = (x.fields().wide(), y.fields().wide());
                if let Some(z) = x.fitted_product(y, Some(mode)) {
                    let want = DotNetDecimal::fit(product(u, v), Some(mode)).unwrap();
                    assert_eq!(z.to_bits(), want.to_bits(), "{x} * {y} {mode:?}");
                    hits += 1;
                }
                let sum = x.checked_add(y).unwrap();
                let want = DotNetDecimal::fit(u.sum(v, false), Some(Rounding::HalfEven));
                assert_eq!(sum, want.unwrap(), "{x} + {y}");
                let mut w = v;
                w.neg = !w.neg;
                let want = DotNetDecimal::fit(u.sum(w, false), Some(Rounding::HalfEven));
                assert_eq!(x.checked_sub(y).unwrap(), want.unwrap(), "{x} - {y}");
                if let Some(z) = x.fitted_quotient(y, Some(mode)) {
                    let want = Value::guarded_quotient(u, v, 77);
                    let want = DotNetDecimal::fit(want, Some(mode)).unwrap();
                    // Equality ignores the trailing zeros.
                    assert_eq!(z, want, "{x} / {y} {mode:?}");
                    let preferred = s.saturating_sub(t);
                    assert!(z.scale() == preferred || z.coefficient() % 10 != 0);
                    hits += 1;
                }
            }
        }
    }
    assert!(hits > 4_000, "{hits}");
    assert_eq!(d("1.44").try_sqrt().unwrap().to_string(), "1.2");
    let z = d("2").try_sqrt().unwrap().to_string();
    assert_eq!(z, "1.4142135623730950488016887242");
    // Rounded negative zero must shed all appended places, including
    // when the retained scale is positive.
    let tiny = DotNetDecimal::new(true, 1, 1).unwrap();
    let huge = DotNetDecimal::new(false, 1 << 95, 0).unwrap();
    let zero = tiny.checked_div(huge).unwrap();
    assert_eq!(zero.to_bits(), [0, 0, 0, 0x8001_0000]);
    let z = d("2").checked_div(d("3")).unwrap().to_string();
    assert_eq!(z, "0.6666666666666666666666666667");
}
