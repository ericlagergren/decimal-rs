//! A final link must succeed with neither a global allocator nor std.
//! The standalone workspace prevents feature unification with comparison.
#![cfg_attr(not(feature = "count"), no_std, no_main)]

#[cfg(feature = "count")]
mod counter;

use core::{
    fmt::{self, Display, Write},
    hint::black_box,
    str::FromStr,
};

#[cfg(feature = "count")]
use numkit::DecimalArithmetic;
use numkit::{
    Compact64, DecimalConvert, DecimalMath, DotNetDecimal, Dpd, Dpd32, Dpd64, Dpd96, Dpd128,
    Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96, Scaled128, Scaled256, d32,
    d64, d96, d128,
};

#[cfg(not(feature = "count"))]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

/// Write each fragment without collecting a string.
#[derive(Debug)]
struct Sink;

impl Write for Sink {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        black_box(text);
        Ok(())
    }
}

/// Instantiate every generic operation for one numeric type.
fn exercise<T: DecimalMath + Display + FromStr + fmt::LowerExp + fmt::UpperExp>() {
    let (Ok(a), Ok(b)) = (
        black_box("0.5").parse::<T>(),
        black_box("1.25").parse::<T>(),
    ) else {
        panic!("unexpected literal rejection");
    };
    let mut cx = numkit::InterchangeContext::default();
    let _ = black_box(cx.scope(|child| child.div(black_box(d64::ONE), black_box(d64::ZERO))));
    let _ = black_box(cx.check());
    let _ = write!(Sink, "{a} {b:.3} {a:e} {b:.4E}");
    let _ = black_box(a.try_sin_cos());
    let _ = black_box(a.try_hypot3(&b, &a));
    let _ = black_box(a.try_powi(-3));
    let _ = black_box(a.try_copy_sign(&b));
    let _ = black_box(a.try_scaleb(-2, numkit::Rounding::Down));
    let _ = black_box(a.try_quantize(1, numkit::Rounding::Floor));
    let _ = black_box(a.try_round_to_int(numkit::Rounding::HalfEven));
    let _ = black_box(a.total_cmp_abs(&b));
    let _ = black_box(a.same_quantum(&b));
    let _ = black_box(a.is_integer());
    let sample = [a, b];
    let _ = black_box(sample.first().map(|x| x.try_polyval(&sample)));
    let _ = black_box(
        sample
            .first()
            .map(|x| x.try_polyval_with_derivative(&sample)),
    );
    let [ref lo, ref hi] = sample;
    let _ = black_box(T::try_polyroot(
        &[lo.clone(), lo.try_neg().unwrap_or_else(|_| lo.clone())],
        lo.clone(),
        hi.clone(),
        2,
    ));
    let _ = black_box(T::try_integrate(
        &sample,
        lo.clone(),
        numkit::Quadrature::Trapezoid,
    ));
    let _ = black_box(lo.try_interpolate(&(lo.clone(), hi.clone()), &(hi.clone(), lo.clone())));
    let _ = black_box(lo.try_erf());
    let _ = black_box(lo.try_gamma());
    let _ = black_box(hi.try_erfc());
    let _ = black_box(T::try_mean(&sample));
    let _ = black_box(T::try_weighted_mean(&sample, &sample));
    let _ = black_box(T::try_norm_l1(&sample));
    let _ = black_box(T::try_norm_l2(&sample));
    let _ = black_box(T::try_norm_inf(&sample));
    let _ = black_box(T::try_rms(&sample));
    let _ = black_box(T::try_sum_squares(&sample));
    let _ = black_box(T::try_mean_square(&sample));
    let [a, b] = sample;
    let _ = black_box(a.try_quantum());
    let _ = black_box(a.try_ulp());
    let _ = black_box(a.try_spacing_up());
    let _ = black_box(a.try_spacing_down());
    let _ = black_box(a.try_ulp_distance(&b));
    let _ = black_box(a.try_next_up_by(17));
    let _ = black_box(a.try_next_down_by(23));
    let _ = black_box(a.try_split());
    let _ = black_box(a.try_fract());
    let _ = black_box(a.try_reduce());
    let _ = black_box(a.try_significand());
    let _ = black_box(a.try_to_ratio());
    let _ = black_box(a.try_continued_fraction().map(|mut terms| terms.next()));
    let _ = black_box(a.try_convergents().map(|mut pairs| pairs.next()));
    let _ = black_box(a.try_limit_denominator(100));
    let _ = black_box(a.digits().next_back());
    let _ = black_box(a.digit_at(-1));
    let _ = black_box(a.fits_precision_scale(4, 2));
    let _ = black_box((
        a.integer_digits(),
        a.significant_digits(),
        a.fractional_digits(),
    ));
    let _ = black_box((a.is_power_of_ten(), a.is_odd(), a.is_even()));
    let _ = black_box(a.partial_cmp(&b));
    let _ = black_box(T::try_from_exact(&a));
    let _ = black_box(T::try_from_rounded(
        &black_box(Fixed256::<70>::MAX),
        numkit::Rounding::Floor,
    ));
    let _ = black_box(T::try_pi());
    let _ = black_box(T::try_e());
    let _ = black_box(a.try_div_rem(&b));
    let _ = black_box(a.try_div_rem_euclid(&b));
    let _ = black_box(a.try_rem_near(&b));
    let _ = black_box(a.try_mul_add_mul(&b, &a, &b));
    let _ = black_box(a.try_mul_sub_mul(&b, &a, &b));
    let _ = black_box(a.cmp_products(&b, &a, &b));
    let _ = black_box(a.try_mul_add(&b, &a));
    for op in [
        T::try_add,
        T::try_sub,
        T::try_mul,
        T::try_div,
        T::try_rem,
        T::try_pow,
        T::try_log,
        T::try_atan2,
        T::try_hypot,
    ] {
        let _ = black_box(op(&a, &b));
    }
    for op in [
        T::try_abs,
        T::try_neg,
        T::try_floor,
        T::try_ceil,
        T::try_trunc,
        T::try_cbrt,
        T::try_exp2,
        T::try_exp_m1,
        T::try_ln_1p,
        T::try_log2,
        T::try_sinh,
        T::try_cosh,
        T::try_tanh,
        T::try_asinh,
        T::try_acosh,
        T::try_atanh,
        T::try_sqrt,
        T::try_exp,
        T::try_ln,
        T::try_log10,
        T::try_sin,
        T::try_sin_pi,
        T::try_cos_pi,
        T::try_cos,
        T::try_tan,
        T::try_asin,
        T::try_acos,
        T::try_atan,
    ] {
        let _ = black_box(op(&a));
    }
}

/// Exercise all fixed-width representations without heap storage.
// SAFETY: This standalone wasm executable defines its only entry point here.
#[cfg_attr(not(feature = "count"), unsafe(no_mangle))]
pub extern "C" fn exercise_decimals() {
    let mut bytes = [0; 32];
    let mut offsets = [0; 4];
    let lanes = black_box([Fixed64::<3>::from_raw(1255); 3]);
    let _ = black_box(Fixed64::std_dev(&lanes, numkit::Population::Sample));
    let _ = black_box(Fixed64::variance(&lanes, numkit::Population::Sample));
    let _ = black_box(Fixed64::covariance(
        &lanes,
        &lanes,
        numkit::Population::Entire,
    ));
    let _ = black_box(numkit::batch::format(&lanes, &mut bytes, &mut offsets));
    black_box((bytes, offsets));
    let mut state = numkit::ExactVariance::<Fixed64<3>>::new();
    let mut pairs = numkit::ExactCovariance::<Fixed64<3>>::new();
    for x in lanes {
        let _ = black_box(state.push(x));
        let _ = black_box(pairs.push(x, x));
    }
    let _ = black_box(state.merge(&state.clone()));
    let _ = black_box(state.std_dev(numkit::Population::Entire));
    let _ = black_box(pairs.covariance(numkit::Population::Sample));
    let mut cents = [Fixed64::<2>::ZERO; 3];
    let _ = black_box(Fixed64::batch_mul_to(
        &lanes,
        &lanes,
        &mut cents,
        numkit::Rounding::HalfEven,
    ));
    black_box(cents);
    let _ = black_box(Fixed64::batch_parse_exact(
        black_box(&["1.20", "2", "-0.01"]),
        &mut cents,
    ));
    black_box(cents);
    #[cfg(feature = "serde")]
    {
        use serde::{
            Deserialize,
            de::value::{Error, StrDeserializer},
        };

        let s = StrDeserializer::<Error>::new(black_box("-123.4500"));
        let _ = black_box(numkit::deserialize_exact::<_, d64>(s));
        let _ = black_box(d64::deserialize(s));
        let _ = black_box(Dpd64::deserialize(s));
        let _ = black_box(Fixed96::<4>::deserialize(s));
        let _ = black_box(DotNetDecimal::deserialize(s));
    }
    let _ = black_box(d64::parse_exact(black_box("123.4500")));
    let _ = black_box(Dpd128::parse_quantum(black_box("0e-9000")));
    let _ = black_box(Dpd32::parse_round(
        black_box("-1.23456789"),
        numkit::Rounding::Floor,
    ));
    let x = black_box(d64::ONE);
    let y = black_box(Dpd64::ONE);
    let mut cx = numkit::InterchangeContext::new(numkit::Rounding::Floor);
    let _ = black_box(cx.checked(|c| {
        let _ = c.record(x.atan2_round(y, c.rounding));
        let _ = c.record(y.ln_1p_round(c.rounding));
        let _ = c.record(x.exp_round(c.rounding));
        let _ = c.record(x.asinh_round(c.rounding));
        let (s, t) = y.sin_cos_round(c.rounding);
        (c.record(s), c.record(t))
    }));
    let _ = black_box((x + y, y - x, x * y, y / x, x % y));
    let _ = black_box(y.mul_add_round(x, y, numkit::Rounding::HalfEven));
    let _ = black_box(x.next_up().next_down().next_toward(d64::ZERO));
    let _ = black_box(x.sqrt_round(numkit::Rounding::Down));
    let _ = black_box(x.rem_round(x, numkit::Rounding::Ceiling));
    let _ = black_box(u128::try_from(x));
    let _ = black_box(Dpd128::try_from(black_box(i128::MIN)));
    macro_rules! rational {
        ($t:ty) => {{
            let r = black_box(<$t>::ONE);
            let _ = black_box((
                r.checked_add(r),
                r.checked_sub(r),
                r.checked_mul(r),
                r.checked_div(r),
            ));
        }};
    }
    let _ = black_box(black_box(Fixed256::<62>::from_i128(125625)).to_rational());
    rational!(numkit::Rational32);
    rational!(numkit::Rational64);
    rational!(numkit::Rational128);
    rational!(numkit::Rational256);
    let q = black_box(numkit::Rational32::from_integer(i32::MIN));
    let wide = numkit::Rational256::from(black_box(numkit::Rational64::from(q)));
    let _ = black_box(numkit::Rational128::try_from(black_box(wide)));
    exercise::<d32>();
    exercise::<d64>();
    exercise::<d96>();
    exercise::<d128>();
    exercise::<Dpd32>();
    exercise::<Dpd64>();
    exercise::<Dpd96>();
    exercise::<Dpd128>();
    exercise::<numkit::Bid256>();
    exercise::<numkit::Dpd256>();
    // Keep the nearby-base power series live in the allocator-free link.
    let x = numkit::Bid256::parse_exact(black_box(
        "3.00000000000000000000000000000000000000000000000000000000000000000005",
    ))
    .unwrap();
    let _ = black_box(x.try_powi_round(black_box(5), numkit::Rounding::HalfEven));
    // Also exercise rejection of a dense coefficient.
    let dense = numkit::Bid256::parse_exact(black_box(
        "3.141592653589793238462643383279502884197169399375105820974944592307816",
    ))
    .unwrap();
    let _ = black_box(dense.try_powi_round(black_box(5), numkit::Rounding::Ceiling));
    if let Ok(x) = numkit::Interval::new(black_box(d64::ONE), black_box(d64::MAX)) {
        let _ = black_box(x.try_div(x));
        let _ = black_box(x.try_mul_add(x, x));
    }
    if let Ok(x) = numkit::Interval::singleton(black_box(Fixed64::<2>::from_raw(123))) {
        let _ = black_box(x.try_square());
        let _ = black_box(x.try_sqrt());
    }
    // Exercise the very last narrow window with and without alloc.
    if let Ok(edge) = numkit::Bid256::parse_exact(black_box("1e32840")) {
        let _ = black_box(edge.sin_cos_round(numkit::Rounding::HalfEven));
    }
    let _ = black_box(numkit::Dpd256::MAX.cos_pi_round(numkit::Rounding::Floor));
    {
        use numkit::PostgresNumeric;
        let mut buf = [0; 48];
        if let Ok(bytes) = black_box(Fixed256::<2>::MAX).write_pg_numeric(&mut buf) {
            let _ = black_box(Fixed256::<2>::from_pg_numeric(black_box(bytes)));
        }
    }
    exercise::<Fixed32<4>>();
    exercise::<Fixed64<2>>();
    exercise::<Fixed96<6>>();
    exercise::<Fixed256<60>>();
    exercise::<Numeric<19, 2>>();
    exercise::<Numeric<76, 60>>();
    let a = black_box(Fixed256::<4>::from_i128(12300));
    let b = black_box(Fixed256::<3>::from_i128(1004));
    let _ = black_box(a.checked_mul_div_to::<3, 4, 2>(b, a, numkit::Rounding::HalfEven));
    let _ = black_box(a.checked_mul_to::<3, 2>(b, numkit::Rounding::HalfEven));
    let _ = black_box(a.rescale_exact::<2>());
    exercise::<Fixed128<18>>();
    {
        let mut buf = [0u8; 32];
        let x = Numeric::<76, 2>::MIN;
        if let Ok(codec) = numkit::ArrowDecimal::new(32, 76, 2, numkit::ByteOrder::Little)
            && codec.write(black_box(&x), &mut buf).is_ok()
        {
            let original = buf;
            let _ = black_box(codec.read(black_box(&original)));
        }
    }
    {
        let mut buf = [0; 32];
        if let Ok(codec) = numkit::ParquetDecimal::new(numkit::ParquetStorage::Bytes, 76, 2)
            && let Ok(bytes) = codec.write(black_box(&Numeric::<76, 2>::MIN), &mut buf)
        {
            let _ = black_box(codec.read(black_box(bytes)));
        }
    }
    {
        let mut buf = [0; 42];
        if let Ok(bytes) = numkit::write_cbor_decimal(black_box(&Scaled256::MIN), &mut buf) {
            let _ = black_box(numkit::read_cbor_decimal(black_box(bytes)));
        }
    }
    exercise::<Scaled96>();
    exercise::<Scaled128>();
    exercise::<Compact64>();
    exercise::<Scaled256>();
    let mut sum = numkit::ExactSum::<d64>::new();
    let _ = black_box(sum.push(black_box(d64::ONE)));
    let _ = black_box(sum.finish_round(numkit::Rounding::HalfEven));
    let mut dot = numkit::ExactDot::<Dpd128>::new();
    let _ = black_box(dot.add_product(black_box(Dpd128::ONE), black_box(Dpd128::ONE)));
    let _ = black_box(dot.finish_round(numkit::Rounding::HalfEven));
    let mut fixed = numkit::ExactDot::<Fixed256<2>>::new();
    let _ = black_box(fixed.add_product(black_box(Fixed256::MIN), black_box(Fixed256::MAX)));
    let _ = black_box(fixed.finish_round::<2>(numkit::Rounding::HalfEven));
    exercise::<DotNetDecimal>();
    let _ = black_box(d64::try_from_exact(&Dpd(black_box(1u32))));
    let _ = black_box(d128::try_from_exact(&Dpd(black_box(1u64))));
    let _ = black_box(Fixed128::<8>::try_from_exact(&Dpd(black_box(1u128))));
}

#[cfg(feature = "count")]
fn main() {
    let before = counter::calls();
    // The packed reducer handles both decimal256 encodings in fixed space.
    let _ = black_box(black_box(numkit::Dpd256::MAX).sin_cos_round(numkit::Rounding::Floor));
    let _ = black_box(black_box(numkit::Bid256::MAX).tan_round(numkit::Rounding::HalfEven));
    // Large individual exponents alone never require a heap buffer.
    let mut sum = numkit::ExactSum::<numkit::Bid256>::new();
    let mut dot = numkit::ExactDot::<numkit::Dpd256>::new();
    for _ in 0..8 {
        sum.push(black_box(numkit::Bid256::MAX)).unwrap();
        dot.add_product(
            black_box(numkit::Dpd256::ONE),
            black_box(numkit::Dpd256::ONE),
        )
        .unwrap();
    }
    sum.merge(&sum.clone()).unwrap();
    let mut nearby = numkit::ExactDot::<numkit::Dpd256>::new();
    let shifted = numkit::Dpd256::ONE
        .scaleb_round(18, numkit::Rounding::HalfEven)
        .0;
    nearby
        .add_product(black_box(shifted), numkit::Dpd256::ONE)
        .unwrap();
    dot.merge(&nearby).unwrap();
    let _ = black_box(sum.finish_round(numkit::Rounding::HalfEven));
    let _ = black_box(dot.finish_round(numkit::Rounding::HalfEven));
    exercise_decimals();
    let a = black_box("9.999999999999999e384".parse::<d64>().unwrap());
    let _ = black_box(a.add_round(a, numkit::Rounding::Down));
    let a = black_box(
        "1.234567890123456789012345678901234"
            .parse::<d128>()
            .unwrap(),
    );
    let b = black_box(
        "1.234567890123456789012345678901234e-10"
            .parse::<d128>()
            .unwrap(),
    );
    let _ = black_box(a + b);
    let _ = black_box(a.try_add(&b));
    let _ = black_box(a.sqrt());
    let p = black_box(Dpd128::from(a));
    let q = black_box(Dpd128::from(b));
    let _ = black_box(p + q);
    let _ = black_box(p.try_add(&q));
    let _ = black_box(p.sqrt());
    let _ = black_box(p.mul_add(q, p));
    let x = black_box(Fixed128::<38>::from_raw(10i128.pow(38)));
    let _ = black_box(x.try_mul(&x));
    let _ = black_box(x.try_sqrt());
    let _ = black_box(x.try_sin_cos_round(numkit::Rounding::Floor));
    let _ = black_box(x.try_exp_round(numkit::Rounding::Ceiling));
    let _ = black_box(x.try_hypot3(&x, &x));
    let _ = black_box(x.try_cbrt());
    let max = DotNetDecimal::new(false, DotNetDecimal::MAX_COEFFICIENT, 0).unwrap();
    let min = DotNetDecimal::new(false, 1, 28).unwrap();
    let _ = black_box(black_box(max).checked_add(black_box(min)));
    assert_eq!(
        counter::calls() - before,
        0,
        "fixed-width operations allocated"
    );

    let before = counter::calls();
    let price = numkit::Decimal::new(-125625, 4);
    let _ = black_box(black_box(&price).to_rational().unwrap());
    assert_eq!(
        counter::calls(),
        before,
        "compact decimal conversion allocated"
    );

    // Construct the inputs before measuring. Reusing a four-word pair
    // must not allocate scratch buffers, even with a mixed-width operand.
    let x =
        numkit::Rational::from_ratio(numkit::BigInt::from(1u8) << 200usize, 3u8.into()).unwrap();
    let y =
        numkit::Rational::from_ratio(numkit::BigInt::from(1u8) << 199usize, 5u8.into()).unwrap();
    let z = numkit::Rational::new(-7, 13).unwrap();
    let before = counter::calls();
    let _ = black_box(black_box(&x) + black_box(&y));
    let _ = black_box(black_box(&x) - black_box(&z));
    let _ = black_box(black_box(&x) * black_box(&z));
    let _ = black_box(black_box(&x).checked_div(black_box(&y)).unwrap());
    let _ = black_box(black_box(&x).cmp(black_box(&y)));
    assert_eq!(
        counter::calls(),
        before,
        "inline rational arithmetic allocated"
    );

    // A promoted integer already owns enough space for these updates.
    let mut acc =
        numkit::Rational::from_ratio(numkit::BigInt::from(1u8) << 1024usize, 1u8.into()).unwrap();
    let before = counter::calls();
    let wide = numkit::Rational256::try_from(black_box(&x)).unwrap();
    let _ = black_box(numkit::Rational::from(black_box(wide)));
    let _ = black_box(numkit::Rational256::try_from(black_box(&acc)));
    let _ = black_box(black_box(&acc).numerator_limbs().fold(0, |a, b| a | b));
    let _ = black_box(black_box(&acc).denominator_limbs().next());
    assert_eq!(counter::calls(), before, "rational conversion allocated");

    let one = numkit::Rational::ONE;
    let before = counter::calls();
    acc += black_box(&one);
    acc -= black_box(&one);
    black_box(&acc);
    assert_eq!(counter::calls(), before, "integer accumulator reallocated");
}
