//! The model against the general code, which was the oracle of the unit tests
//! before. Remove this file together with that code.

use super::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, MODES, Number,
    Rounding, Word, operands::Case,
};

macro_rules! general {
    ($($test:ident $a:ident $b:ident;)+) => {$(
        #[test]
        fn $test() {
            let m = $a::model();
            macro_rules! same {
                ($got:expr, $want:expr, $label:expr) => {{
                    let ((z, f), want) = ($got, m.expect::<$a>($want));
                    assert_eq!((z.raw(), f), want, "{:?}", $label);
                }};
            }
            let single = |x: Number, places: i64, r: Rounding| {
                let a: $a = m.write(x);
                same!(a.rare_sqrt(r), m.sqrt(x, r), (x, r));
                same!(a.rare_quantize(places, r), m.quantize(x, places, r), (x, places, r));
                same!(a.rare_scaleb(places as i32, r), m.scaleb(x, places, r), (x, places, r));
            };
            let pair = |case: Case<2>| {
                let Case { args: [x, y], minus, mode: r } = case;
                let (a, same): ($a, $a) = (m.write(x), m.write(y));
                let b = m.write::<$b>(y).tag_bits();
                same!(a.rare_sum(b, minus, r), m.add(x, y, minus, r), case);
                same!(a.rare_product(b, r), m.multiply(x, y, r), case);
                same!(a.rare_quotient(b, r), m.divide(x, y, r), case);
                same!(a.rare_remainder(b, r), m.remainder(x, y, r), case);
                assert_eq!(a.rare_compare(same), m.compare(x, y), "{case:?}");
                assert_eq!(a.rare_total_order(same), m.total_order(x, y), "{case:?}");
            };
            let several = |case: Case<4>| {
                let Case { args: [x, y, z, w], minus, mode: r } = case;
                let a: $a = m.write(x);
                let rest = [y, z, w].map(|x| m.write::<$b>(x).tag_bits());
                let [b, c, _] = rest;
                same!(a.rare_fused(b, c, r), m.fused(x, y, z, r), case);
                same!(a.rare_products(rest, minus, r), m.products(case.args, minus, r), case);
                assert_eq!(a.rare_compare_products(rest), m.compare_products(case.args), "{case:?}");
            };
            // Without optimization, thin out the samples further.
            let step = |n| if cfg!(debug_assertions) { n } else { 1 };
            for case in m.pairs().step_by(step(7)) {
                pair(case);
                if let [x, Number::Finite { exp, .. }] = case.args {
                    single(x, -exp, case.mode);
                }
            }
            m.products_of_four().step_by(step(3)).for_each(several);
            let some = if cfg!(debug_assertions) { 500 } else { 100_000 };
            for (i, args) in m.scattered().take(some).enumerate() {
                let (minus, mode) = (i % 2 == 0, MODES[(i / 2) % 8]);
                let [x, y, ..] = args;
                pair(Case { args: [x, y], minus, mode });
                several(Case { args, minus, mode });
                if let Number::Finite { exp, .. } = y {
                    single(x, -exp, mode);
                }
                // Products with an exponent next to the third one.
                let near = |x: Number| match x {
                    Number::Finite { neg, coeff, exp } => Number::finite(neg, coeff, exp / 2),
                    x => x,
                };
                several(Case { args: [near(x), near(y), args[2], args[3]], minus, mode });
            }
            let all = m.boundaries();
            let n = all.len();
            for i in 0..n * n {
                let args = [all[i / n], all[i % n]];
                for r in MODES.into_iter().step_by(step(4)) {
                    for minus in [false, true] {
                        pair(Case { args, minus, mode: r });
                    }
                }
            }
            for x in &all {
                for e in [m.etiny(), m.emin(), 0, m.etop(), m.emax] {
                    for r in MODES {
                        for d in [-1, 0, 1] {
                            single(*x, d - e, r);
                        }
                    }
                }
            }
            for i in (0..n * n * n).step_by(step(29)) {
                let [j, k, l] = [i / n / n, i / n % n, i % n];
                several(Case {
                    args: [j, k, l, (7 * j + 11 * k + 13 * l) % n].map(|i| all[i]),
                    minus: i % 2 == 0,
                    mode: MODES[(i / 2) % 8],
                });
            }
        }
    )+};
}
general! {
    general32 Bid32 Dpd32;
    general_packed32 Dpd32 Bid32;
    general64 Bid64 Dpd64;
    general_packed64 Dpd64 Bid64;
    general96 Bid96 Dpd96;
    general_packed96 Dpd96 Bid96;
    general128 Bid128 Dpd128;
    general_packed128 Dpd128 Bid128;
    general256 Bid256 Dpd256;
    general_packed256 Dpd256 Bid256;
}
