//! Fixed-width release timings. Inputs and formatting are outside the timed loop.

use std::{hint::black_box, time::Instant};

use decimal::{
    Compact64, DecimalArithmetic, DecimalFused, DecimalRoots, DotNetDecimal, Fixed32, Fixed64,
    Fixed96, Fixed128, Fixed256, Numeric, Rounding, Scaled96, Scaled128, Scaled256, d32, d64, d128,
};

fn measure<T: core::fmt::Debug>(name: &str, mut f: impl FnMut() -> T) {
    let result = f();
    let mut n = 32u64;
    loop {
        let start = Instant::now();
        for _ in 0..n {
            black_box(f());
        }
        let elapsed = start.elapsed().as_nanos();
        if elapsed >= 8_000_000 {
            println!("{name}\t{n}\t{elapsed}\t{result:?}");
            return;
        }
        n *= 2;
    }
}

/// Measure narrow and wide columns with the same input values.
fn numeric_layout() -> Result<(), decimal::ConversionError> {
    macro_rules! column {
        ($p:literal) => {{
            type Cell = Numeric<$p, 2>;
            let values = (0..262144)
                .map(|i| Cell::from_i128(i % 199 - 99))
                .collect::<Result<Vec<_>, _>>()?;
            measure(concat!("Numeric ", stringify!($p), " scan 262144"), || {
                black_box(values.as_slice()).iter().fold(0u64, |sum, x| {
                    let [low, ..] = x.raw();
                    sum.wrapping_add(low)
                })
            });
            let a = Cell::from_i128(49)?;
            measure(concat!("Numeric ", stringify!($p), " exact dot"), || {
                let mut dot = decimal::ExactDot::<Cell>::new();
                for _ in 0..5 {
                    dot.add_product(black_box(a), black_box(a))?;
                }
                dot.finish_round::<2>(Rounding::HalfEven)
            });
            measure(concat!("Numeric ", stringify!($p), " add"), || {
                black_box(a).checked_add(black_box(a))
            });
        }};
    }
    column!(2);
    column!(9);
    column!(19);
    column!(38);
    column!(76);
    Ok(())
}

/// Sample full-width and equal coefficients without timing input generation.
/// Keep the equal inputs in separate black boxes so their equality is not
/// known to the optimizer. Report the operation count and total nanoseconds.
fn scaled_division() {
    let mut seed = 244353u128;
    let mut next = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 1) as i128
    };
    let mut pairs = Vec::with_capacity(4096);
    for _ in 0..4096 {
        pairs.push((Scaled128::new(next(), 0), Scaled128::new(next() | 1, 0)));
    }
    for (kind, equal) in [("wide", false), ("equal", true)] {
        for automatic in [false, true] {
            let op = if automatic {
                "checked_div"
            } else {
                "checked_div_to(12)"
            };
            for sample in 0..16 {
                let start = Instant::now();
                for _ in 0..12 {
                    for &(a, b) in black_box(&pairs) {
                        let x = black_box(a);
                        let y = black_box(if equal { a } else { b });
                        let result = if automatic {
                            x.checked_div(y, Rounding::HalfEven)
                        } else {
                            x.checked_div_to(y, 12, Rounding::HalfEven)
                        };
                        let _ = black_box(result);
                    }
                }
                let ns = start.elapsed().as_nanos();
                println!(
                    "Scaled128 {kind} {op}\t{}\t{ns}\tsample {sample}",
                    12 * pairs.len()
                );
            }
        }
    }
}

/// Compare the small table, packed windows, and the near-pole retry.
/// Keep the exponent and input conversion outside the measurement.
fn radian_reduction() -> Result<(), decimal::ConversionError> {
    let last = decimal::Bid256::parse_exact("1e32840")?;
    measure("Bid256 sin_cos table", || {
        black_box(last).sin_cos_round(Rounding::HalfEven)
    });
    #[cfg(feature = "alloc")]
    {
        use decimal::{Bid256, Dpd256};
        let next = Bid256::parse_exact("1e32841")?;
        measure("Bid256 sin_cos packed", || {
            black_box(next).sin_cos_round(Rounding::HalfEven)
        });
        let scaled = Scaled128::new(1, -33000);
        measure("Scaled128 tan packed", || black_box(scaled).try_tan());
        measure("Dpd256 sin_cos MAX", || {
            black_box(Dpd256::MAX).sin_cos_round(Rounding::HalfEven)
        });
        measure("Bid256 tan MAX", || {
            black_box(Bid256::MAX).tan_round(Rounding::HalfEven)
        });
        let pole = Dpd256::parse_exact(
            "5663070068480535443168035392373115737729416826353876955399358661382106e33000",
        )?;
        measure("Dpd256 tan near pole", || {
            black_box(pole).tan_round(Rounding::HalfEven)
        });
        // Sweep disjoint windows to expose cache effects at varying exponents.
        let mut inputs = [Bid256::ONE; 64];
        for (i, v) in inputs.iter_mut().enumerate() {
            *v = Bid256::parse_exact(&format!("1e{}", 33000 + i * 24001))?;
        }
        let mut iter = inputs.iter().cycle();
        measure("Bid256 sin_cos varying", || {
            let v = iter.next().copied().unwrap_or(Bid256::ONE);
            black_box(v).sin_cos_round(Rounding::HalfEven)
        });
    }
    Ok(())
}

/// Measure initialization, accumulation and final rounding together.
/// Include both nearby exponents and a span covering the entire format.
#[cfg(feature = "alloc")]
fn adaptive_reductions() {
    use decimal::{ExactDot, ExactSum};
    macro_rules! check {
        ($ty:ty) => {{
            type B = $ty;
            let format = stringify!($ty);
            for (name, x, y) in [
                ("near", B::ONE, B::ONE),
                ("full", B::MAX, B::MIN_POSITIVE_SUBNORMAL),
            ] {
                measure(&format!("{format} exact sum {name}"), || {
                    let mut sum = ExactSum::<B>::new();
                    for term in black_box([x, y, -x]) {
                        sum.push(term)?;
                    }
                    Ok::<_, decimal::ConversionError>(sum.finish_round(Rounding::HalfEven))
                });
                measure(&format!("{format} exact dot {name}"), || {
                    let mut dot = ExactDot::<B>::new();
                    for term in black_box([x, y, -x]) {
                        dot.add_product(term, term.try_abs()?)?;
                    }
                    Ok::<_, decimal::ConversionError>(dot.finish_round(Rounding::HalfEven))
                });
            }
        }};
    }
    check!(decimal::Bid96);
    check!(decimal::Bid128);
    check!(decimal::Bid256);
}

/// Scan a working set larger than the inner caches. Report one batch per iteration.
fn scaled128_layout() {
    let values: Vec<_> = (0..262144)
        .map(|i| Scaled128::new((i128::from(i) << 70) - 451, i % 9))
        .collect();
    measure("Scaled128 scan 262144", || {
        black_box(values.as_slice()).iter().fold(0i128, |acc, x| {
            acc.wrapping_add(x.coefficient())
                .wrapping_add(i128::from(x.scale()))
        })
    });
    measure("Scaled128 pack", || {
        Scaled128::new(black_box(i128::MIN + 7), black_box(-3))
    });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    scaled128_layout();
    let signed = Scaled128::new(-125, 2);
    measure("Scaled128 checked_abs", || black_box(signed).checked_abs());
    measure("Scaled128 integer", || black_box(signed).is_integer());
    measure("Numeric precision", || {
        black_box(Numeric::<19, 2>::MAX).precision()
    });
    radian_reduction()?;
    #[cfg(feature = "alloc")]
    adaptive_reductions();
    scaled_division();
    let x = decimal::Interval::new("-1.25".parse::<d64>()?, "1.5".parse()?)?;
    let y = decimal::Interval::new("2.75".parse::<d64>()?, "3.0".parse()?)?;
    measure("interval d64 mul", || black_box(x).try_mul(black_box(y)));
    measure("interval d64 div", || black_box(x).try_div(black_box(y)));
    measure("interval d64 fma", || {
        black_box(x).try_mul_add(black_box(y), black_box(x))
    });
    let z = decimal::Interval::new(Fixed64::<2>::from_raw(-125), Fixed64::from_raw(150))?;
    measure("interval Fixed64 square", || black_box(z).try_square());
    let x = "123.45".parse::<d64>()?;
    measure("d64 l1", || d64::norm_l1(black_box(&[x; 16])));
    measure("d64 l2", || d64::norm_l2(black_box(&[x, d64::ONE])));
    measure("d64 inf", || d64::norm_inf(black_box(&[x; 16])));
    measure("Fixed256 rms", || {
        Fixed256::<2>::rms(black_box(&[Fixed256::MAX, Fixed256::ZERO]))
    });
    measure("Scaled128 squares", || {
        Scaled128::sum_squares(black_box(&[Scaled128::new(1234, 2); 4]))
    });
    measure("d64 weighted mean", || {
        d64::weighted_mean(black_box(&[x, d64::ONE]), black_box(&[x, x]))
    });
    measure("Fixed256 weighted mean", || {
        Fixed256::<2>::weighted_mean(
            black_box(&[Fixed256::MAX; 4]),
            black_box(&[Fixed256::MAX; 4]),
        )
    });
    measure("Scaled128 sparse weights", || {
        Scaled128::weighted_mean(
            black_box(&[Scaled128::new(3, 0); 2]),
            black_box(&[Scaled128::MAX, Scaled128::new(1, i32::MAX)]),
        )
    });
    measure("d64 mean 32", || d64::mean(black_box(&[x; 32])));
    measure("Fixed256 mean 8", || {
        Fixed256::<2>::mean(black_box(&[Fixed256::MAX; 8]))
    });
    measure("Scaled128 sparse mean", || {
        Scaled128::mean(black_box(&[Scaled128::MAX, Scaled128::new(1, i32::MAX)]))
    });
    measure("d64 quantum", || black_box(x).quantum());
    measure("d64 spacing", || black_box(d64::ONE).spacing_down());
    measure("d64 next up 1", || black_box(x).next_up_by(1));
    measure("d64 next up 10^12", || {
        black_box(x).next_up_by(1_000_000_000_000)
    });
    measure("Fixed64 ulp", || black_box(Fixed64::<2>::MIN).ulp());
    measure("Scaled256 full distance", || {
        black_box(Scaled256::MIN).ulp_distance(&black_box(Scaled256::MAX))
    });
    measure("d64 split", || black_box(x).split());
    measure("d64 significand", || black_box(x).significand());
    measure("Fixed256 split", || black_box(Fixed256::<52>::MIN).split());
    measure("Scaled128 reduce", || {
        black_box(Scaled128::new(123000000, 5)).reduce()
    });
    measure("Fixed64 ratio", || {
        black_box(Fixed64::<6>::from_raw(-123125)).to_ratio()
    });
    measure("d64 digit at", || black_box(x).digit_at(-2));
    measure("d64 digits", || {
        black_box(x).digits().map(u32::from).sum::<u32>()
    });
    measure("Scaled128 precision scale", || {
        black_box(Scaled128::new(12000, 4)).fits_precision_scale(7, 2)
    });
    measure("Fixed256 digits", || {
        black_box(Fixed256::<0>::MIN)
            .digits()
            .map(u32::from)
            .sum::<u32>()
    });
    let y = "2.50".parse::<d64>()?;
    let m = "9.999999999999999e384".parse::<d64>()?;
    measure("d32 add", || black_box(d32::ONE) + black_box(d32::ONE));
    measure("d64 add", || black_box(x) + black_box(y));
    measure("d64 generic add", || black_box(x).try_add(&black_box(y)));
    let mut cx = decimal::InterchangeContext::default();
    measure("d64 context add", || {
        let z = cx.add(black_box(x), black_box(y));
        (z, cx.clear_status())
    });
    measure("d64 scoped div", || {
        cx.scope(|cx| cx.div(black_box(x), black_box(y)))
    });
    measure("d64 mul", || black_box(x) * black_box(y));
    measure("d64 short fma", || {
        black_box(x).mul_add(black_box(y), black_box(x))
    });
    let u = "9.876543210987654".parse::<d64>()?;
    let v = "1.234567890123456".parse::<d64>()?;
    measure("d64 full fma", || {
        black_box(u).mul_add(black_box(v), black_box(u))
    });
    measure("d64 concrete product sum", || {
        black_box(u).const_mul_add_mul(black_box(v), black_box(x), black_box(y))
    });
    let full = Scaled256::new(Fixed256::<0>::MAX.raw(), 76);
    let small = Scaled256::from_i128(1, 300);
    measure("Scaled256 wide product alignment", || {
        black_box(full).checked_mul_sub_mul(
            black_box(full),
            black_box(small),
            black_box(small),
            Rounding::HalfEven,
        )
    });
    measure("d64 fused product sum", || {
        black_box(u).mul_add_mul(black_box(v), black_box(x), black_box(y))
    });
    measure("d64 fused cancellation", || {
        black_box(u).mul_sub_mul(black_box(v), black_box(v), black_box(u))
    });
    measure("d64 compare products", || {
        black_box(u).cmp_products(&black_box(v), &black_box(x), &black_box(y))
    });
    let t = Fixed256::<2>::MAX;
    measure("Fixed256 fused cancellation", || {
        black_box(t).try_mul_sub_mul(&black_box(t), &black_box(t), &black_box(t))
    });
    let price = "123.45".parse::<d128>()?;
    let rate = "2.50".parse::<d128>()?;
    measure("d128 short fma", || {
        black_box(price).mul_add(black_box(rate), black_box(price))
    });
    measure("d64 div_rem", || black_box(x).checked_div_rem(black_box(y)));
    let amount = Fixed64::<2>::from_raw(-12345);
    let step = Fixed64::<2>::from_raw(250);
    measure("Fixed64 div_rem_euclid", || {
        black_box(amount).checked_div_rem_euclid(black_box(step))
    });
    let divisor = Fixed256::<0>::from_i128(97);
    measure("Fixed256 div_rem", || {
        black_box(Fixed256::<0>::MAX).checked_div_rem(black_box(divisor))
    });
    let remote = Scaled128::new(7, i32::MAX);
    measure("Scaled128 extreme rem_near", || {
        black_box(Scaled128::new(1, i32::MIN)).checked_rem_near(black_box(remote))
    });
    measure("d64 div", || black_box(x) / black_box(y));
    let data = [x, y, -x, -y, x, y, -x, -y];
    measure("d64 sequential sum 8", || {
        black_box(data).into_iter().sum::<d64>()
    });
    let mut mean = decimal::ExactSum::<d128>::new();
    for term in [d128::MAX, d128::ONE, d128::MIN] {
        mean.push(term)?;
    }
    measure("d128 streaming mean cancellation", || {
        black_box(&mean).mean_round(Rounding::HalfEven)
    });
    measure("d64 exact sum 8", || {
        let mut acc = decimal::ExactSum::<d64>::new();
        for t in black_box(data) {
            acc.push(t)?;
        }
        Ok::<_, decimal::ConversionError>(acc.finish_round(Rounding::HalfEven))
    });
    measure("d64 exact dot 8", || {
        let mut acc = decimal::ExactDot::<d64>::new();
        for t in black_box(data) {
            acc.add_product(t, t)?;
        }
        Ok::<_, decimal::ConversionError>(acc.finish_round(Rounding::HalfEven))
    });
    measure("Fixed64 exact dot 8", || {
        let mut acc = decimal::ExactDot::<Fixed64<2>>::new();
        for n in black_box([100, 20, 50, 10, -40, 70, 80, 90]) {
            let v = Fixed64::from_raw(n);
            acc.add_product(v, v)?;
        }
        acc.finish_round::<2>(Rounding::HalfEven)
    });
    measure("d64 overflow", || {
        black_box(m).add_round(black_box(m), Rounding::Down)
    });
    measure("d64 sqrt", || black_box(x).sqrt());
    measure("d64 quantize", || {
        black_box(x).quantize_round(1, Rounding::HalfEven)
    });
    measure("d64 cube root", || black_box(x).cbrt());
    measure("d64 hypot3", || {
        black_box(x).hypot3(black_box(x), black_box(d64::ONE))
    });
    measure("d64 generic sqrt", || DecimalRoots::try_sqrt(&black_box(x)));
    measure("d64 sin", || black_box(x).try_sin());
    measure("d64 inherent sin", || black_box(x).sin());
    measure("d64 pi directed", || {
        d64::pi_round(black_box(Rounding::Down))
    });
    let a = "1.234567890123456789012345678901234".parse::<d128>()?;
    let b = "1.234567890123456789012345678901234e-10".parse::<d128>()?;
    let z = "123.45".parse::<d128>()?;
    measure("d128 add", || black_box(a) + black_box(b));
    measure("d128 generic add", || black_box(a).try_add(&black_box(b)));
    measure("d128 sqrt", || black_box(z).sqrt());
    measure("d128 full sqrt", || black_box(a).sqrt());
    let square = "15239.9025".parse::<d128>()?;
    measure("d128 exact sqrt", || black_box(square).sqrt());
    let tiny = "2e-6176".parse::<d128>()?;
    measure("d128 tiny sqrt", || black_box(tiny).sqrt());
    measure("d128 fma", || {
        black_box(a).mul_add(black_box(b), black_box(z))
    });
    let a = DotNetDecimal::new(false, DotNetDecimal::MAX_COEFFICIENT, 0)?;
    let b = DotNetDecimal::new(false, 1, 28)?;
    measure("DotNetDecimal add", || {
        black_box(a).checked_add(black_box(b))
    });
    // Identical inputs and exact results across all four layouts.
    macro_rules! compare {
        ($ty:ty) => {{
            let a = "123.46".parse::<$ty>()?;
            let b = "2.00".parse::<$ty>()?;
            measure(concat!(stringify!($ty), " common add"), || {
                black_box(a).try_add(&black_box(b))
            });
            measure(concat!(stringify!($ty), " common mul"), || {
                black_box(a).try_mul(&black_box(b))
            });
            measure(concat!(stringify!($ty), " common div"), || {
                black_box(a).try_div(&black_box(b))
            });
            measure(concat!(stringify!($ty), " common fma"), || {
                black_box(a).try_mul_add(&black_box(b), &black_box(a))
            });
        }};
    }
    compare!(Numeric<18, 2>);
    compare!(Fixed256<2>);
    let carry = Scaled96::new(999995, 3)?;
    numeric_layout()?;
    measure("Numeric precision carry", || {
        <Numeric<5, 2> as decimal::DecimalConvert>::try_from_rounded(
            black_box(&carry),
            Rounding::HalfEven,
        )
    });
    {
        let mut buf = [0u8; 32];
        let x = Numeric::<76, 2>::MIN;
        let codec = decimal::ArrowDecimal::new(32, 76, 2, decimal::ByteOrder::Little)?;
        codec.write(black_box(&x), &mut buf)?;
        let original = buf;
        measure("Arrow Decimal256 write", || {
            codec
                .write(black_box(&x), &mut buf)
                .map(|()| black_box(buf))
        });
        measure("Arrow Decimal256 read", || codec.read(black_box(&original)));
    }
    {
        let mut buf = [0; 32];
        let codec = decimal::ParquetDecimal::new(decimal::ParquetStorage::Bytes, 76, 2)?;
        let x = Numeric::<76, 2>::MIN;
        let mut original = [0; 32];
        let bytes = codec.write(&x, &mut original)?;
        measure("Parquet bytes write", || {
            codec
                .write(black_box(&x), black_box(&mut buf))
                .map(|b| black_box(b).len())
        });
        measure("Parquet bytes read", || codec.read(black_box(bytes)));
    }
    {
        let mut buf = [0; 42];
        let mut original = [0; 42];
        let x = Scaled256::MIN;
        let bytes = decimal::write_cbor_decimal(&x, &mut original)?;
        measure("CBOR tag 4 write", || {
            decimal::write_cbor_decimal(black_box(&x), black_box(&mut buf))
                .map(|b| black_box(b).len())
        });
        measure("CBOR tag 4 read", || {
            decimal::read_cbor_decimal(black_box(bytes))
        });
    }
    compare!(Compact64);
    compare!(Scaled96);
    compare!(Fixed64<2>);
    compare!(d64);
    compare!(decimal::Bid96);
    compare!(decimal::Dpd96);
    compare!(decimal::Bid256);
    compare!(decimal::Dpd256);
    let a = "9.999999999999999999999999999999999999999999999999999999999999999999997"
        .parse::<decimal::Bid256>()?;
    let b = "3.141592653589793238462643383279502884197169399375105820974944592307816"
        .parse::<decimal::Dpd256>()?;
    measure("Bid256 full mul", || black_box(a) * black_box(a));
    measure("Dpd256 full div", || black_box(b) / black_box(a));
    measure("Bid256 full fma", || {
        black_box(a).mul_add(black_box(b), black_box(a))
    });
    measure("Bid256 full sqrt", || black_box(a).try_sqrt());
    measure("Bid256 to DPD", || black_box(a).to_dpd_bits());
    let a = "9.999999999999999999999997".parse::<decimal::Bid96>()?;
    let b = "3.141592653589793238462643".parse::<decimal::Dpd96>()?;
    measure("Bid96 full mul", || black_box(a) * black_box(a));
    measure("Dpd96 full div", || black_box(b) / black_box(a));
    measure("Bid96 full sqrt", || black_box(a).try_sqrt());
    measure("Bid96 to DPD", || black_box(a).to_dpd_bits());
    let a = "123.450".parse::<Scaled96>()?;
    let b = "3.25".parse::<Scaled96>()?;
    measure("Scaled96 add", || black_box(a).try_add(&black_box(b)));
    measure("Scaled96 mul", || black_box(a).try_mul(&black_box(b)));
    measure("Scaled96 div", || black_box(a).try_div(&black_box(b)));
    measure("Scaled96 fma", || {
        black_box(a).try_mul_add(&black_box(b), &black_box(a))
    });
    let a = "123456789012345678901234567890.12345".parse::<Scaled128>()?;
    let b = "3.25".parse::<Scaled128>()?;
    measure("Scaled128 add", || black_box(a).try_add(&black_box(b)));
    measure("Scaled128 mul", || black_box(a).try_mul(&black_box(b)));
    measure("Scaled128 div", || black_box(a).try_div(&black_box(b)));
    measure("Scaled128 fma", || {
        black_box(a).try_mul_add(&black_box(b), &black_box(a))
    });
    measure("Scaled128 widening", || {
        black_box(a).checked_widening_mul(black_box(a))
    });
    let a = Scaled256::new(Fixed256::<0>::MAX.raw(), 63);
    let b = Scaled256::new(Fixed256::<0>::MIN.raw(), 71);
    measure("Scaled256 add", || {
        black_box(a).checked_add(black_box(Scaled256::from_i128(-1, 63)))
    });
    measure("Scaled256 mul", || black_box(a).try_mul(&black_box(b)));
    measure("Scaled256 div", || black_box(a).try_div(&black_box(b)));
    measure("Scaled256 fma", || {
        black_box(a).try_mul_add(&black_box(b), &black_box(a))
    });
    let a =
        "3.141592653589793238462643383279502884197169399375105820974944".parse::<Fixed256<60>>()?;
    let b = "2.125".parse::<Fixed256<60>>()?;
    measure("Fixed256 add", || black_box(a).try_add(&black_box(b)));
    measure("Fixed256 mul", || black_box(a).try_mul(&black_box(b)));
    measure("Fixed256 div", || black_box(a).try_div(&black_box(b)));
    measure("Fixed256 sqrt", || black_box(a).try_sqrt());
    measure("Fixed256 sqrt ceil", || {
        black_box(a).try_sqrt_round(Rounding::Ceiling)
    });
    measure("Fixed256 fma", || {
        black_box(a).try_mul_add(&black_box(b), &black_box(a))
    });
    {
        use decimal::PostgresNumeric;
        let v = Fixed128::<4>::from_raw(-1234500);
        let mut buf = [0; 48];
        let bytes = v.write_pg_numeric(&mut buf)?;
        measure("PostgreSQL decode", || {
            Fixed128::<4>::from_pg_numeric(black_box(bytes))
        });
        measure("PostgreSQL encode", || {
            black_box(v)
                .write_pg_numeric(&mut [0; 48])
                .map(|b| black_box(b).len())
        });
    }
    measure("Fixed64 parse rounded", || {
        Fixed64::<2>::parse_round(black_box("-1234.567"), Rounding::HalfEven)
    });
    let literal = "9".repeat(76);
    measure("Numeric parse 76 digits", || {
        Numeric::<76, 0>::parse_exact(black_box(literal.as_str()))
    });
    let cost = Fixed64::<2>::from_raw(12345);
    let qty = Fixed64::<2>::from_raw(325);
    measure("Fixed64 cents fma", || {
        black_box(cost).try_mul_add(&black_box(qty), &black_box(cost))
    });
    let big = Fixed128::<2>::from_raw(i128::MAX);
    let credit = Fixed128::<2>::from_raw(i128::MIN);
    measure("Fixed128 cancelling fma", || {
        black_box(big).try_mul_add(&black_box(Fixed128::from_raw(200)), &black_box(credit))
    });
    let large = Fixed128::<38>::from_raw(i128::MIN);
    let high = Fixed128::<38>::from_raw(i128::MAX);
    measure("Fixed128 wide fma", || {
        black_box(large).try_mul_add(&black_box(high), &black_box(high))
    });
    let x = Fixed32::<2>::from_raw(12345);
    let y = Fixed32::<2>::from_raw(250);
    measure("Fixed32 add", || black_box(x).try_add(&black_box(y)));
    measure("Fixed32 mul", || black_box(x).try_mul(&black_box(y)));
    measure("Fixed32 div", || black_box(x).try_div(&black_box(y)));
    let x = Fixed64::<2>::from_raw(12345);
    measure("Fixed64 add", || black_box(x).try_add(&black_box(x)));
    measure("Fixed64 cents sqrt", || black_box(x).try_sqrt());
    measure("Fixed64 floor", || black_box(x).try_floor());
    measure("Fixed64 sin floor", || {
        black_box(x).try_sin_round(Rounding::Floor)
    });
    measure("Fixed64 powi ceil", || {
        black_box(x).try_powi_round(-2, Rounding::Ceiling)
    });
    measure("Fixed64 hypot", || black_box(x).try_hypot(&black_box(x)));
    let exact = Fixed64::<2>::from_raw(225);
    measure("Fixed64 exact sqrt", || black_box(exact).try_sqrt());
    let wide = Fixed128::<18>::from_raw(10i128.pow(18) + 1);
    measure("Fixed128 compact sqrt", || black_box(wide).try_sqrt());
    let operand = "12345.675".parse::<d128>()?;
    measure("Numeric from BID128 const", || {
        Numeric::<19, 2>::const_from_rounded(black_box(operand).const_operand(), Rounding::HalfEven)
    });
    measure("Numeric from BID128 trait", || {
        <Numeric<19, 2> as decimal::DecimalConvert>::try_from_rounded(
            &black_box(operand),
            Rounding::HalfEven,
        )
    });
    let price = Fixed64::<4>::from_raw(12300);
    let units = Fixed64::<3>::from_raw(1004);
    measure("Fixed64 mixed product", || {
        black_box(price).checked_mul_to::<3, 2>(black_box(units), Rounding::HalfEven)
    });
    measure("Fixed64 mixed midpoint", || {
        black_box(Fixed64::<3>::from_raw(-1255))
            .checked_mul_to::<0, 2>(black_box(Fixed64::from_raw(3)), Rounding::HalfEven)
    });
    measure("Fixed64 mixed expand", || {
        black_box(price).checked_mul_to::<3, 9>(black_box(units), Rounding::HalfEven)
    });
    measure("Fixed128 mixed wide", || {
        black_box(Fixed128::<20>::MAX)
            .checked_mul_to::<20, 0>(black_box(Fixed128::MAX), Rounding::HalfEven)
    });
    measure("Fixed64 mixed quotient", || {
        black_box(price).checked_div_to::<3, 2>(black_box(units), Rounding::HalfEven)
    });
    measure("Fixed64 mixed mul_div", || {
        black_box(price).checked_mul_div_to::<3, 2, 2>(
            black_box(units),
            black_box(x),
            Rounding::HalfEven,
        )
    });
    measure("Fixed256 mixed mul_div", || {
        black_box(a).checked_mul_div_to::<60, 60, 18>(
            black_box(a),
            black_box(b),
            Rounding::HalfEven,
        )
    });
    let k = Fixed64::<-3>::from_raw(12345);
    measure("Fixed64 negative mul", || {
        black_box(k).try_mul(&black_box(k))
    });
    measure("Fixed64 negative div", || {
        black_box(k).try_div(&black_box(Fixed64::from_raw(2)))
    });
    measure("Fixed64 negative div recurring", || {
        black_box(k).try_div(&black_box(Fixed64::from_raw(7)))
    });
    let lhs = Fixed128::<2>::from_raw(12345);
    let rhs = Fixed128::<2>::from_raw(79);
    measure("Fixed128 const division", || {
        black_box(lhs).const_div(black_box(rhs), Rounding::HalfEven)
    });
    measure("Fixed128 runtime division", || {
        black_box(lhs).checked_div(black_box(rhs), Rounding::HalfEven)
    });
    measure("Fixed128 const ratio", || {
        black_box(lhs).const_mul_div_to::<2, 2, 2>(
            black_box(rhs),
            black_box(lhs),
            Rounding::HalfEven,
        )
    });
    let large = Fixed128::<-1>::from_raw(i128::MIN);
    measure("Fixed128 negative div large divisor", || {
        black_box(large).checked_div(black_box(large), Rounding::Floor)
    });
    let x = Fixed96::<24>::from_raw(10i128.pow(24))?;
    measure("Fixed96 div", || black_box(x).try_div(&black_box(x)));
    let x = Fixed128::<38>::from_raw(10i128.pow(38));
    measure("Fixed128 mul", || black_box(x).try_mul(&black_box(x)));
    measure("Fixed128 sqrt", || black_box(x).try_sqrt());
    Ok(())
}
