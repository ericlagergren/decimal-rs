//! The public operations on the operands that the kernels treat apart:
//! special values, zero divisors and both exponent limits. Every operation
//! runs in the two encodings, at run time and as a constant function.

use std::{format, vec::Vec};

use super::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, MODES, Number, U256,
    Word, operands::random,
};

/// Compare the bits and all conditions.
macro_rules! same {
    ($got:expr, $want:expr, $($label:tt)+) => {{
        let ((z, f), want) = ($got, $want);
        assert_eq!((z.raw(), f), want, $($label)+);
    }};
}

/// The canonical operands and the redundant words of one encoding.
fn all<const B: usize, const L: usize>(m: &super::Model<B, L>, dpd: bool) -> Vec<(U256, Number)> {
    let mut all: Vec<_> = m
        .boundaries()
        .iter()
        .map(|x| (m.encode(*x, dpd), *x))
        .collect();
    all.extend(m.redundant(dpd));
    all
}

/// Finite, infinite, a NaN, a signaling NaN and a zero.
fn kind(x: Number) -> (bool, bool, bool, bool, bool) {
    let signaling = matches!(
        x,
        Number::Nan {
            signaling: true,
            ..
        }
    );
    (
        matches!(x, Number::Finite { .. }),
        matches!(x, Number::Infinite { .. }),
        matches!(x, Number::Nan { .. }),
        signaling,
        matches!(x, Number::Finite { coeff, .. } if coeff.is_zero()),
    )
}

macro_rules! limits {
    ($($words:ident $single:ident $pair:ident $several:ident $scattered:ident $a:ident $b:ident;)+) => {$(
        /// Any word at all, and the same with each kind of leading bits.
        #[test]
        fn $words() {
            let m = $a::model();
            let words = if cfg!(debug_assertions) { 1_000 } else { 100_000 };
            let k = size_of::<$a>() * 8;
            for (i, word) in random().take(words).enumerate() {
                let lead = U256::from(i % 32) << (k - 6);
                let word = word >> (256 - k);
                let some = word & !(U256::from(31) << (k - 6)) | lead;
                for word in [word, some] {
                    let (a, x) = ($a::from_raw(word), m.decode(word, $a::DPD));
                    let bits = m.encode(x, $a::DPD);
                    assert_eq!(a.canonical().raw(), bits, "{word:x}");
                    assert_eq!(a.is_canonical(), word == bits, "{word:x}");
                    assert_eq!($b::from(a).raw(), m.encode(x, $b::DPD), "{word:x}");
                }
            }
        }

        /// Operations on one number.
        #[test]
        fn $single() {
            let m = $a::model();
            // The library shares the encoder, so read the words directly.
            for (word, x) in all(&m, $a::DPD) {
                assert_eq!(m.decode(word, $a::DPD), x);
                let a = $a::from_raw(word);
                for z in [a.canonical(), $a::from($b::from(a))] {
                    assert_eq!(z.raw(), m.encode(x, $a::DPD), "{word:x}");
                }
                assert_eq!(a.is_canonical(), word == m.encode(x, $a::DPD), "{word:x}");
                for (z, dpd) in [(a.to_bid_bits(), false), (a.to_dpd_bits(), true)] {
                    assert_eq!($a::from_bits(z).raw(), m.encode(x, dpd), "{word:x}");
                }
                assert_eq!((a.is_finite(), a.is_infinite(), a.is_nan(), a.is_signaling(), a.is_zero()), kind(x), "{word:x}");
                assert_eq!(m.read(a.next_up()), m.neighbor(x, false), "{x:?}");
                assert_eq!(m.read(a.next_down()), m.neighbor(x, true), "{x:?}");
                for r in MODES {
                    same!(a.sqrt_round(r), m.expect::<$a>(m.sqrt(x, r)), "sqrt {x:?} {r:?}");
                    same!(a.round_to_int(r), m.expect::<$a>(m.integral(x, r)), "{x:?} {r:?}");
                    let ends = [m.etiny(), m.emin(), 0, m.etop(), m.emax];
                    let wide = [i64::MIN, i64::MAX].map(|e| (e, r));
                    let near = ends.iter().flat_map(|e| [-m.p, -2, -1, 0, 1, 2, m.p].map(|d| (e + d, r)));
                    for (e, r) in near.chain(wide) {
                        let scale = e.saturating_neg();
                        same!(a.quantize_round(scale, r), m.expect::<$a>(m.quantize(x, scale, r)), "quantize {x:?} {e} {r:?}");
                    }
                }
                // Move the exponent across and next to both limits.
                let Number::Finite { exp, .. } = x else {
                    same!(a.scaleb_round(5, MODES[0]), m.expect::<$a>(m.scaleb(x, 5, MODES[0])), "{x:?}");
                    continue;
                };
                for end in [m.etiny(), m.emin(), m.etop(), m.emax] {
                    for d in [-m.p - 2, -m.p, 1 - m.p, -3, -2, -1, 0, 1, 2, m.p - 1, m.p] {
                        for r in MODES {
                            let power = end + d - exp;
                            same!(a.scaleb_round(power as i32, r), m.expect::<$a>(m.scaleb(x, power, r)), "scaleb {x:?} {power} {r:?}");
                        }
                    }
                }
                for power in [i32::MIN, i32::MAX] {
                    for r in MODES {
                        same!(a.scaleb_round(power, r), m.expect::<$a>(m.scaleb(x, power.into(), r)), "scaleb {x:?} {power} {r:?}");
                    }
                }
            }
        }

        /// Every pair of operands.
        #[test]
        fn $pair() {
            let m = $a::model();
            let left = all(&m, $a::DPD);
            for (i, (word, x)) in left.iter().enumerate() {
                let (a, x) = ($a::from_raw(*word), *x);
                for (j, (word, y)) in left.iter().enumerate() {
                    let (b, y) = ($a::from_raw(*word), *y);
                    assert_eq!(a.partial_cmp(&b), m.compare(x, y), "{x:?} {y:?}");
                    assert_eq!(a.total_cmp(&b), m.total_order(x, y), "{x:?} {y:?}");
                    assert_eq!(m.read(a.next_toward(b)), m.toward(x, y), "{x:?} {y:?}");
                    for (k, r) in MODES.into_iter().enumerate() {
                        // Without optimization, take a sample.
                        if cfg!(debug_assertions) && (i + 3 * j + k) % 8 != 0 {
                            continue;
                        }
                        for minus in [false, true] {
                            let want = m.expect::<$a>(m.add(x, y, minus, r));
                            let z = if minus { a.const_sub_round(b, r) } else { a.const_add_round(b, r) };
                            same!(z, want, "{x:?} {y:?} {minus} {r:?}");
                        }
                        same!(a.const_mul_round(b, r), m.expect::<$a>(m.multiply(x, y, r)), "{x:?} * {y:?} {r:?}");
                        same!(a.const_div_round(b, r), m.expect::<$a>(m.divide(x, y, r)), "{x:?} / {y:?} {r:?}");
                        same!(a.const_rem_round(b, r), m.expect::<$a>(m.remainder(x, y, r)), "{x:?} % {y:?} {r:?}");
                    }
                }
                for (j, (word, y)) in all(&m, $b::DPD).iter().enumerate() {
                    let (b, y) = ($b::from_raw(*word), *y);
                    for (k, r) in MODES.into_iter().enumerate() {
                        if cfg!(debug_assertions) && (3 * i + j + k) % 8 != 0 {
                            continue;
                        }
                        same!(a.add_round(b, r), m.expect::<$a>(m.add(x, y, false, r)), "{x:?} + {y:?} {r:?}");
                        same!(a.sub_round(b, r), m.expect::<$a>(m.add(x, y, true, r)), "{x:?} - {y:?} {r:?}");
                        same!(a.mul_round(b, r), m.expect::<$a>(m.multiply(x, y, r)), "{x:?} * {y:?} {r:?}");
                        same!(a.div_round(b, r), m.expect::<$a>(m.divide(x, y, r)), "{x:?} / {y:?} {r:?}");
                        same!(a.rem_round(b, r), m.expect::<$a>(m.remainder(x, y, r)), "{x:?} % {y:?} {r:?}");
                    }
                }
            }
        }

        /// Triples of operands, each with some fourth one.
        #[test]
        fn $several() {
            let m = $a::model();
            let (own, other) = (all(&m, $a::DPD), all(&m, $b::DPD));
            let n = own.len();

            // Without optimization, take a sample.
            let step = if cfg!(debug_assertions) { 23 } else { 1 };
            for i in (0..n * n * n).step_by(step) {
                let [j, k, l] = [i / n / n, i / n % n, i % n];
                let h = (7 * j + 11 * k + 13 * l) % n;
                let r = MODES[(i / 2) % 8];
                let minus = i % 2 == 0;
                let ([x, y, z, w], [a, b, c, d]) = (
                    [j, k, l, h].map(|i| own[i].1),
                    [j, k, l, h].map(|i| $a::from_raw(own[i].0)),
                );
                let want = m.expect::<$a>(m.fused(x, y, z, r));
                same!(a.const_mul_add_round(b, c, r), want, "{x:?} {y:?} {z:?} {r:?}");
                let want = m.expect::<$a>(m.products([x, y, z, w], minus, r));
                let got = if minus { a.const_mul_sub_mul_round(b, c, d, r) } else { a.const_mul_add_mul_round(b, c, d, r) };
                same!(got, want, "{x:?} {y:?} {z:?} {w:?} {minus} {r:?}");
                let want = m.compare_products([x, y, z, w]);
                assert_eq!(a.const_cmp_products(b, c, d), want, "{x:?} {y:?} {z:?} {w:?}");
                // The same places in the list of the other encoding.
                let ([_, y, z, w], [_, b, c, d]) = (
                    [j, k, l, h].map(|i| other[i % other.len()].1),
                    [j, k, l, h].map(|i| $b::from_raw(other[i % other.len()].0)),
                );
                let want = m.expect::<$a>(m.fused(x, y, z, r));
                same!(a.mul_add_round(b, c, r), want, "{x:?} {y:?} {z:?} {r:?}");
                let want = m.expect::<$a>(m.products([x, y, z, w], minus, r));
                let got = if minus { a.mul_sub_mul_round(b, c, d, r) } else { a.mul_add_mul_round(b, c, d, r) };
                same!(got, want, "{x:?} {y:?} {z:?} {w:?} {minus} {r:?}");
                let want = m.compare_products([x, y, z, w]);
                assert_eq!(a.cmp_products(&b, &c, &d), want, "{x:?} {y:?} {z:?} {w:?}");
            }
        }

        /// Random operands, in mixed encodings.
        #[test]
        fn $scattered() {
            let m = $a::model();
            let some = if cfg!(debug_assertions) { 300 } else { 100_000 };
            for (i, args) in m.scattered().take(some).enumerate() {
                let (minus, r) = (i % 2 == 0, MODES[(i / 2) % 8]);
                let ([x, y, z, _], label) = (args, format!("{args:?} {minus} {r:?}"));
                let (a, [b, c, d]) = (m.write::<$a>(x), [1, 2, 3].map(|i| m.write::<$b>(args[i])));
                same!(a.add_round(b, r), m.expect::<$a>(m.add(x, y, false, r)), "{label}");
                same!(a.sub_round(b, r), m.expect::<$a>(m.add(x, y, true, r)), "{label}");
                same!(a.mul_round(b, r), m.expect::<$a>(m.multiply(x, y, r)), "{label}");
                same!(a.div_round(b, r), m.expect::<$a>(m.divide(x, y, r)), "{label}");
                same!(a.rem_round(b, r), m.expect::<$a>(m.remainder(x, y, r)), "{label}");
                same!(a.sqrt_round(r), m.expect::<$a>(m.sqrt(x, r)), "{label}");
                same!(a.mul_add_round(b, c, r), m.expect::<$a>(m.fused(x, y, z, r)), "{label}");
                let got = if minus { a.mul_sub_mul_round(b, c, d, r) } else { a.mul_add_mul_round(b, c, d, r) };
                same!(got, m.expect::<$a>(m.products(args, minus, r)), "{label}");
            }
        }
    )+};
}
limits! {
    words32 one32 two32 more32 random32 Bid32 Dpd32;
    words_packed32 one_packed32 two_packed32 more_packed32 random_packed32 Dpd32 Bid32;
    words64 one64 two64 more64 random64 Bid64 Dpd64;
    words_packed64 one_packed64 two_packed64 more_packed64 random_packed64 Dpd64 Bid64;
    words96 one96 two96 more96 random96 Bid96 Dpd96;
    words_packed96 one_packed96 two_packed96 more_packed96 random_packed96 Dpd96 Bid96;
    words128 one128 two128 more128 random128 Bid128 Dpd128;
    words_packed128 one_packed128 two_packed128 more_packed128 random_packed128 Dpd128 Bid128;
    words256 one256 two256 more256 random256 Bid256 Dpd256;
    words_packed256 one_packed256 two_packed256 more_packed256 random_packed256 Dpd256 Bid256;
}
