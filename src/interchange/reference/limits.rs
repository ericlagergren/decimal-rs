//! Random operands whose results are next to the exponent limits, with
//! special values among them, and every quantum near a coefficient.
//!
//! The out-of-line functions answer every operand, so call them directly as
//! well as through the public methods.

use super::{
    super::narrow::tests::coefficients, Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96,
    Dpd128, Dpd256, MODES, Number, Rounding, Status, U256, Word,
};

/// Compare the bits and all conditions of several ways to one result.
macro_rules! same {
    ($m:ident $a:ident $label:ident, $want:expr, $($got:expr),+) => {{
        let want = $m.expect::<$a>($want);
        $({
            let (z, f) = $got;
            assert_eq!((z.raw(), f), want, "{:?}", $label);
        })+
    }};
}

macro_rules! limits {
    ($($test:ident $a:ident $b:ident;)+) => {$(
        #[test]
        fn $test() {
            let m = $a::model();
            let some = if cfg!(debug_assertions) { 1_500 } else { 100_000 };
            for (i, args) in m.edges().take(some).enumerate() {
                let (minus, r) = (i % 2 == 0, MODES[(i / 2) % 8]);
                let [x, y, z, _] = args;
                let (a, [b, c, d]) = (m.write::<$a>(x), [1, 2, 3].map(|i| m.write::<$b>(args[i])));
                let [e, f, g] = [b, c, d].map(|x| x.tag_bits());
                let label = (args, minus, r);
                same!(m $a label, m.add(x, y, minus, r), if minus { a.sub_round(b, r) } else { a.add_round(b, r) });
                same!(m $a label, m.multiply(x, y, r), a.mul_round(b, r), a.edge_product(e, r));
                same!(m $a label, m.divide(x, y, r), a.div_round(b, r), a.edge_quotient(e, r));
                same!(m $a label, m.remainder(x, y, r), a.rem_round(b, r), a.edge_remainder(e, r));
                same!(m $a label, m.fused(x, y, z, r), a.mul_add_round(b, c, r), a.edge_fused(e, f, r));
                let got = if minus { a.mul_sub_mul_round(b, c, d, r) } else { a.mul_add_mul_round(b, c, d, r) };
                same!(m $a label, m.products(args, minus, r), got, a.edge_products([e, f, g], minus, r));
                assert_eq!(a.cmp_products(&b, &c, &d), m.compare_products(args), "{args:?}");
                let same = m.write::<$a>(y);
                assert_eq!(a.partial_cmp(&same), m.compare(x, y), "{args:?}");
                assert_eq!(a.total_cmp(&same), m.total_order(x, y), "{args:?}");
                same!(m $a label, m.sqrt(x, r), a.sqrt_round(r));
                same!(m $a label, m.integral(x, r), a.round_to_int(r));
                // Move the first number to the exponent of the third one.
                let (Number::Finite { exp: d, .. }, Number::Finite { exp: e, .. }) = (x, z) else {
                    continue;
                };
                let power = (e - d) as i32;
                same!(m $a label, m.scaleb(x, e - d, r), a.scaleb_round(power, r), a.edge_scaleb(power, r));
                for e in [e, d + (e - d) % m.p, e + m.p] {
                    same!(m $a label, m.quantize(x, -e, r), a.quantize_round(-e, r), a.edge_quantize(-e, r));
                }
            }
        }
    )+};
}

limits! {
    limits32 Bid32 Dpd32;
    limits_packed32 Dpd32 Bid32;
    limits64 Bid64 Dpd64;
    limits_packed64 Dpd64 Bid64;
    limits96 Bid96 Dpd96;
    limits_packed96 Dpd96 Bid96;
    limits128 Bid128 Dpd128;
    limits_packed128 Dpd128 Bid128;
    limits256 Bid256 Dpd256;
    limits_packed256 Dpd256 Bid256;
}

/// Every quantum near the exponent of powers of ten, their neighbors and
/// midpoints, across both exponent limits.
#[test]
fn quantizing_rounds_once() {
    macro_rules! check {
        ($($t:ident)+) => {$({
            let m = $t::model();
            let limit = 10u128.pow(m.p as u32);
            let numbers = core::iter::once(0).chain(coefficients(m.p as u32));
            for (i, n) in numbers.filter(|n| *n < limit).enumerate() {
                for exp in [m.etiny(), m.emin(), -2, m.etop()] {
                    let x = Number::finite(i % 2 == 0, U256::from(n), exp);
                    let a: $t = m.write(x);
                    for (j, e) in (exp - m.p - 1..=exp + m.p + 2).enumerate() {
                        for (k, r) in MODES.into_iter().enumerate() {
                            // Without optimization, take a sample.
                            if cfg!(debug_assertions) && (i + 3 * j + k) % 8 != 0 {
                                continue;
                            }
                            check(a.quantize_round(-e, r), m.expect::<$t>(m.quantize(x, -e, r)), (x, e, r));
                        }
                    }
                }
            }
        })+};
    }
    fn check<T: Word>((z, f): (T, Status), want: (U256, Status), label: (Number, i64, Rounding)) {
        assert_eq!((z.raw(), f), want, "{label:?}");
    }
    check!(Bid32 Bid64 Bid96 Bid128);
}

/// Exercise both scale choices, scaled dividends near 2^128 and divisors
/// near 2^64. Check signed results, preferred exponents and flags.
#[test]
fn division_scales() {
    macro_rules! check {
        ($($t:ident)+) => {$({
            let m = $t::model();
            let ten = U256::from(10);
            let low = ten.pow(U256::from($t::DIGITS - 1));
            let max = low * ten - U256::ONE;
            let boundary = U256::ONE << 64usize;
            for d in [
                U256::ONE,
                U256::from(2),
                U256::from(37),
                ten.pow(U256::from(13)),
                ten.pow(U256::from(14)),
                boundary - U256::ONE,
                boundary,
                boundary + U256::ONE,
                low - U256::ONE,
                low,
                max,
            ] {
                if d > max {
                    continue;
                }
                for (a, b) in [(max, d), (d, max), (low, d), (d, low), (d, d), (U256::ONE, d)] {
                    for e in [m.etiny(), -2, m.etop()] {
                        let x = Number::finite(true, a, e);
                        let y = Number::finite(false, b, -1);
                        let (a, b): ($t, $t) = (m.write(x), m.write(y));
                        for r in MODES {
                            let label = (x, y, r);
                            same!(m $t label, m.divide(x, y, r), a.div_round(b, r), a.const_div_round(b, r));
                        }
                    }
                }
            }
        })+};
    }
    check!(Bid32 Bid64 Bid96 Bid128 Bid256);
}
