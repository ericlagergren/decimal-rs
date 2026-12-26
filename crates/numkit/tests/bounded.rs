//! Cross-check the bounded kernels against the arbitrary precision path.

use numkit::{Context, Dpd32, Dpd64, Dpd128, Rounding, d32, d64, d128};

/// Generate reproducible raw encodings, including noncanonical coefficients.
fn word(seed: &mut u128) -> u128 {
    *seed ^= *seed << 23;
    *seed ^= *seed >> 17;
    *seed ^= *seed << 26;
    *seed
}

#[test]
fn interchange() {
    let modes = [
        Rounding::HalfEven,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
        Rounding::Down,
        Rounding::Up,
        Rounding::Floor,
        Rounding::Ceiling,
        Rounding::ZeroFiveUp,
    ];
    macro_rules! check {
        ($t:ty, $other:ty, $ctx:ident) => {{
            for mode in modes {
                for x in [<$t>::MAX, <$t>::MIN] {
                    let mut ctx = Context::$ctx.with_rounding(mode);
                    let z = ctx.add(&x, &x);
                    let bits = <$t>::round_from(&z, mode).0.to_bits();
                    let (sum, flags) = x.add_round(x, mode);
                    assert_eq!((sum.to_bits(), flags), (bits, ctx.status()));
                }
            }
            let mut seed = 7219;
            let mut next = || <$t>::from_bits(word(&mut seed) as _);
            for i in 0..if cfg!(debug_assertions) { 512 } else { 32768 } {
                let (a, b, c) = (next(), next(), next());
                let mode = modes[i % modes.len()];
                let mut ctx = Context::$ctx.with_rounding(mode);
                macro_rules! compare {
                    ($got:expr, $want:expr) => {{
                        let (z, flags) = $got;
                        let expected = $want;
                        let bits = <$t>::round_from(&expected, mode).0.to_bits();
                        assert_eq!(
                            (z.to_bits(), flags),
                            (bits, ctx.clear_status()),
                            "{} {a} {b} {c} {mode:?} {z} vs {expected}",
                            stringify!($got)
                        );
                    }};
                }
                compare!(a.add_round(b, mode), ctx.add(&a, &b));
                compare!(a.sub_round(b, mode), ctx.sub(&a, &b));
                compare!(a.mul_round(b, mode), ctx.mul(&a, &b));
                compare!(a.div_round(b, mode), ctx.div(&a, &b));
                compare!(a.mul_add_round(b, c, mode), ctx.fma(&a, &b, &c));
                compare!(a.sqrt_round(mode), ctx.sqrt_round(&a, mode));
                compare!(a.rem_round(b, mode), ctx.rem(&a, &b));
                // Interpret the same raw bits in the other encoding. Generating
                // the operand by transcoding b would miss redundant words.
                let y = <$other>::from_bits(b.to_bits());
                compare!(a.add_round(y, mode), ctx.add(&a, &y));
                compare!(a.sub_round(y, mode), ctx.sub(&a, &y));
                compare!(a.mul_round(y, mode), ctx.mul(&a, &y));
                compare!(a.div_round(y, mode), ctx.div(&a, &y));
                compare!(a.rem_round(y, mode), ctx.rem(&a, &y));
                compare!(a.mul_add_round(y, c, mode), ctx.fma(&a, &y, &c));
                let x = a.to_decimal();
                let power = ((i / 8) % 201) as i32 - 100;
                compare!(
                    a.scaleb_round(power, mode),
                    ctx.scaleb(&x, &numkit::Decimal::from(power))
                );
                let scale = x.scale() + ((i / 8) % 81) as i64 - 40;
                compare!(a.quantize_round(scale, mode), ctx.quantize(&x, scale));
                compare!(a.round_to_int(mode), ctx.round_to_int(&x));
                let mut ctx = Context::$ctx;
                for (z, want) in [
                    (a.next_up(), ctx.next_plus(&x)),
                    (a.next_down(), ctx.next_minus(&x)),
                    (a.next_toward(b), ctx.next_toward(&x, &b.to_decimal())),
                ] {
                    assert_eq!(
                        z.to_bits(),
                        <$t>::round_from(&want, mode).0.to_bits(),
                        "neighbor {a} -> {z} vs {want}"
                    );
                }
                let root = ctx.sqrt(&a);
                assert_eq!(
                    a.sqrt().to_bits(),
                    <$t>::round_from(&root, mode).0.to_bits(),
                    "sqrt {a} vs {root}"
                );
                let rem = ctx.rem(&a, &b);
                assert_eq!(
                    (a % b).to_bits(),
                    <$t>::round_from(&rem, mode).0.to_bits(),
                    "{a} % {b} vs {rem}"
                );
                assert_eq!(a.total_cmp(&b), a.to_decimal().total_cmp(&b.to_decimal()));
                assert_eq!(a.to_string(), a.to_decimal().to_string());
            }
        }};
    }
    check!(d32, Dpd32, DECIMAL32);
    check!(d64, Dpd64, DECIMAL64);
    check!(d128, Dpd128, DECIMAL128);
    check!(Dpd32, d32, DECIMAL32);
    check!(Dpd64, d64, DECIMAL64);
    check!(Dpd128, d128, DECIMAL128);
}

#[test]
fn elementary() {
    let mut ctx = Context::new(85).unwrap();
    let y = "-3.25".parse::<d128>().unwrap();
    for s in [
        "0.001",
        "1",
        "0.9999999999999999999999999999999999",
        "0.5",
        "0.89",
        "0.1",
        "1.000000000000000000000000000000001",
        "2",
        "123.45",
        "12345",
        "1e-500",
    ] {
        let x = s.parse::<d128>().unwrap();
        macro_rules! compare {
            ($got:expr, $want:expr) => {{
                let want = d128::round_from(&$want, Rounding::HalfEven).0;
                assert_eq!(
                    $got,
                    Ok(want),
                    "{} at {x}, expected {want}",
                    stringify!($got)
                );
            }};
        }
        compare!(x.try_sin(), ctx.sin(&x));
        compare!(x.try_cos(), ctx.cos(&x));
        compare!(x.try_tan(), ctx.tan(&x));
        compare!(x.try_atan(), ctx.atan(&x));
        compare!(x.try_atan2(&y), ctx.atan2(&x, &y));
        compare!(x.try_ln(), ctx.ln(&x));
        compare!(x.try_log10(), ctx.log10(&x));
        compare!(x.try_exp(), ctx.exp(&x));
        compare!(x.try_pow(&y), ctx.pow(&x, &y));
        compare!(x.try_hypot(&y), ctx.hypot(&x, &y));
        if x <= d128::ONE {
            compare!(x.try_asin(), ctx.asin(&x));
            compare!(x.try_acos(), ctx.acos(&x));
        }
    }
}
