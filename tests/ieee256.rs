//! Full-width, mixed-encoding and range boundaries for decimal256.
use decimal::{
    Bid256 as B, Bits256 as U, ConversionError, DecimalConvert, Dpd, Dpd256 as D, ExactDot,
    ExactSum, Fixed256,
    Rounding::{Ceiling, Floor, HalfEven},
    Status,
};

#[test]
fn raw_fields() {
    const ONE: D = D::from_bid_bits(B::ONE.to_bits());
    assert_eq!(size_of::<B>(), 32);
    assert_eq!(size_of::<D>(), 32);
    assert_eq!(B::ONE.to_bits(), U::ONE | (U::from(1_572_932) << 233usize));
    assert_eq!(
        ONE.to_bits(),
        U::ONE | (U::from(8) << 250usize) | (U::from(524356) << 230usize)
    );
    assert_eq!(B::MAX_COEFFICIENT, U::from(10).pow(U::from(70)) - U::ONE);
    assert!(B::from_bits(B::MAX_COEFFICIENT + U::ONE).is_zero());
    let steer = B::from_bits((U::from(3) << 253usize) | (U::from(44) << 231usize));
    assert!(steer.is_zero());
    assert_eq!(steer.exponent(), 44 - 1_572_932);
    let mut seed = 987133u64;
    for _ in 0..2048 {
        let bits = U::from_limbs(core::array::from_fn(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        }));
        let b = B::from_bits(bits);
        let d = D::from_bits(bits);
        assert_eq!(B::from_le_bytes(b.to_le_bytes()).to_bits(), bits);
        assert_eq!(D::from_be_bytes(d.to_be_bytes()).to_bits(), bits);
        assert_eq!(D::from(B::from(d)).to_bits(), d.canonical().to_bits());
        assert_eq!(B::from(D::from(b)).to_bits(), b.canonical().to_bits());
        assert_eq!((-(-Dpd(bits))).to_bits(), bits);
    }
}

#[test]
fn conversions() {
    let n = "9".repeat(70);
    let a = B::parse_quantum(&n).unwrap();
    assert_eq!(a.precision(), 70);
    assert_eq!(a.to_string(), n);
    assert_eq!(
        a.to_string(),
        D::try_from_exact(&Fixed256::<0>::try_from_exact(&a).unwrap())
            .unwrap()
            .to_string()
    );
    assert!(u128::try_from(a).is_err());
    assert_eq!(
        B::try_from(u128::MAX).and_then(u128::try_from),
        Ok(u128::MAX)
    );
    for text in ["-sNaN123", "NaN999999"] {
        let small = decimal::Bid32::parse_exact(text).unwrap();
        assert_eq!(B::try_from_exact(&small).unwrap().to_string(), text);
        assert_eq!(D::try_from_exact(&small).unwrap().to_string(), text);
    }
    let name = format!("-sNaN{}", "7".repeat(69));
    let d = D::parse_exact(&name).unwrap();
    assert_eq!(B::from(d).to_string(), name);
    assert_eq!(
        B::try_from_exact(&Dpd(d.to_bits())).unwrap().to_string(),
        name
    );
    assert_eq!(
        decimal::d64::try_from_exact(&d),
        Err(ConversionError::Inexact)
    );
    assert_eq!(
        decimal::d64::try_from_rounded(&d, Floor)
            .unwrap()
            .to_string(),
        "-sNaN777777777777777"
    );
    let (z, f) = d.add_round(a, Floor);
    assert_eq!(z.to_string(), name.replace("sNaN", "NaN"));
    assert_eq!(f, Status::INVALID_OPERATION);
    assert!(B::parse_exact(&format!("NaN{n}")).is_err());
    assert_eq!(D::from(-B::ZERO).to_string(), "-0");
}

#[test]
fn rounding() {
    let tiny = B::MIN_POSITIVE_SUBNORMAL;
    assert_eq!(B::parse_exact("1e-1572932"), Ok(tiny));
    assert_eq!(B::parse_exact("1e-1572863"), Ok(B::MIN_POSITIVE));
    assert_eq!(tiny.next_down(), B::ZERO);
    assert_eq!(B::ONE.next_up() - B::ONE, B::EPSILON);
    assert_eq!(
        B::ONE - B::ONE.next_down(),
        B::parse_exact("1e-70").unwrap()
    );
    assert_eq!(B::MAX.next_up(), B::INFINITY);
    assert_eq!(B::INFINITY.next_down(), B::MAX);
    let (z, f) = D::parse_round("5e-1572933", HalfEven).unwrap();
    assert!(z.is_zero());
    assert_eq!(
        f,
        Status::UNDERFLOW | Status::SUBNORMAL | Status::INEXACT | Status::ROUNDED | Status::CLAMPED
    );
    let (z, f) = B::MAX.add_round(tiny, Ceiling);
    assert_eq!(z, B::INFINITY);
    assert_eq!(f, Status::OVERFLOW | Status::INEXACT | Status::ROUNDED);
    assert_eq!(B::ONE.sub_round(tiny, Floor).0, B::ONE.next_down());
    assert_eq!(
        B::ONE.div_round(D::ZERO, HalfEven),
        (B::INFINITY, Status::DIVISION_BY_ZERO)
    );
    assert_eq!(
        (B::ONE / "3".parse::<D>().unwrap()).to_string(),
        format!("0.{}", "3".repeat(70))
    );
    assert_eq!(
        D::from(B::ONE).quantize_round(69, HalfEven).0.precision(),
        70
    );
    assert_eq!(
        B::ONE.quantize_round(70, HalfEven).1,
        Status::INVALID_OPERATION
    );
    let a = B::ONE.next_up();
    let b = D::from(B::ONE - B::EPSILON);
    assert_eq!(a.mul_add(b, -B::ONE), B::parse_exact("-1e-138").unwrap());
    assert!(a.mul_add_round(D::ONE, -a, Floor).0.is_sign_negative());
    assert_eq!(
        B::MAX.rem_round(D::ONE, Floor).1,
        Status::INVALID_OPERATION | Status::DIVISION_IMPOSSIBLE
    );
    assert_eq!(
        "2".parse::<B>().unwrap().sqrt().to_string(),
        "1.414213562373095048801688724209698078569671875376948073176679737990732"
    );
}

#[test]
fn elementary() {
    assert_eq!(
        B::ONE.exp_round(HalfEven).0.to_string(),
        "2.718281828459045235360287471352662497757247093699959574966967627724077"
    );
    assert_eq!(
        D::ONE.sin_round(HalfEven).0.to_string(),
        "0.8414709848078965066525023216302989996225630607983710656727517099919104"
    );
    #[cfg(not(feature = "alloc"))]
    assert_eq!(D::MAX.sin_round(Floor).1, Status::INSUFFICIENT_STORAGE);
    assert_eq!(B::MAX.cos_pi_round(HalfEven).0, B::ONE);
    assert!(
        D::MIN_POSITIVE_SUBNORMAL
            .ln_round(HalfEven)
            .0
            .is_sign_negative()
    );
    assert_eq!(
        B::parse_exact("1e1572864").unwrap().log10_round(Floor),
        (B::try_from(1572864).unwrap(), Status::EMPTY)
    );
    assert_eq!(
        B::try_from(100000)
            .unwrap()
            .exp_round(HalfEven)
            .0
            .exponent(),
        43360
    );
}

#[test]
fn exact_accumulators() {
    // With alloc the entire operation must fit on a small stack. The
    // core-only layout has one copy of each accumulator, 4 MiB in all.
    #[cfg(feature = "alloc")]
    let stack = 128 << 10;
    #[cfg(not(feature = "alloc"))]
    let stack = 5 << 20;
    std::thread::Builder::new()
        .stack_size(stack)
        .spawn(|| {
            let mut s = ExactSum::<B>::new();
            for v in [B::MAX, B::MIN_POSITIVE_SUBNORMAL, B::MIN] {
                s.push(v).unwrap();
            }
            assert_eq!(s.finish_round(HalfEven).0, B::MIN_POSITIVE_SUBNORMAL);
            let mut dot = ExactDot::<D>::new();
            let x = D::parse_exact(&"9".repeat(70)).unwrap();
            let y = x.scaleb_round(17 - (2 * 1_572_932) % 18, HalfEven).0;
            dot.add_product(x, y).unwrap();
            assert_eq!(dot.finish_round(HalfEven), x.mul_round(y, HalfEven));
            dot.add_product(D::ONE, D::ONE).unwrap();
            dot.add_product(x, -y).unwrap();
            assert_eq!(dot.finish_round(HalfEven).0, D::ONE);
        })
        .unwrap()
        .join()
        .unwrap();
}

/// A static accumulator keeps every bin off the stack in all builds.
/// Finishing and averaging only borrow it, so it can also continue.
#[test]
fn static_accumulators() {
    use std::sync::Mutex;
    static SUM: Mutex<ExactSum<D>> = Mutex::new(ExactSum::new());
    static OTHER: Mutex<ExactSum<D>> = Mutex::new(ExactSum::new());
    static DOT: Mutex<ExactDot<B>> = Mutex::new(ExactDot::new());
    std::thread::Builder::new()
        .stack_size(128 << 10)
        .spawn(|| {
            let mut sum = SUM.lock().unwrap();
            let mut other = OTHER.lock().unwrap();
            sum.push(D::MAX).unwrap();
            sum.push(D::ONE).unwrap();
            assert_eq!(sum.finish_round(HalfEven).0, D::MAX);
            other.push(D::MIN).unwrap();
            sum.merge(&other).unwrap();
            assert_eq!(sum.finish_round(HalfEven), (D::ONE, Status::EMPTY));
            assert_eq!(
                sum.mean_round(Floor).unwrap().0,
                D::ONE / D::try_from(3).unwrap()
            );
            other.clone_from(&sum);
            assert_eq!(other.finish_round(HalfEven).0, D::ONE);

            let mut dot = DOT.lock().unwrap();
            assert_eq!(dot.finish_round(HalfEven).0, B::ZERO);
            for (x, y) in [(B::MAX, B::MAX), (B::ONE, B::ONE), (B::MIN, B::MAX)] {
                dot.add_product(x, y).unwrap();
            }
            assert_eq!(dot.finish_round(HalfEven), (B::ONE, Status::EMPTY));
        })
        .unwrap()
        .join()
        .unwrap();
}

/// One local accumulator fits on the default stack of a main thread and
/// of a spawned thread, respectively, with only the bins themselves.
#[test]
fn local_accumulators() {
    fn on(stack: usize, f: fn()) {
        std::thread::Builder::new()
            .stack_size(stack)
            .spawn(f)
            .unwrap()
            .join()
            .unwrap();
    }
    on(3 << 20, || {
        let mut dot = ExactDot::<B>::new();
        dot.add_product(B::ONE, B::ONE).unwrap();
        assert_eq!(dot.finish_round(HalfEven).0, B::ONE);
    });
    on(2 << 20, || {
        let mut sum = ExactSum::<B>::new();
        sum.push(B::ONE).unwrap();
        assert_eq!(sum.finish_round(HalfEven).0, B::ONE);
    });
}

#[cfg(feature = "alloc")]
#[test]
fn compare_with_arbitrary_precision() {
    use decimal::{Context, Rounding};
    let inputs = [
        "1.000000000000000000000000000000000000000000000000000000000000000000001",
        "-9.999999999999999999999999999999999999999999999999999999999999999999999",
        "1E-145",
        "1E165",
        "7.25",
        "-5.20202020202020202020202E-130",
    ];
    for mode in [
        HalfEven,
        Rounding::Up,
        Rounding::Down,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Floor,
        Ceiling,
        Rounding::ZeroFiveUp,
    ] {
        for x in inputs {
            let a = x.parse::<B>().unwrap();
            for y in inputs {
                let b = y.parse::<D>().unwrap();
                let mut cx = Context::DECIMAL256.with_rounding(mode);
                macro_rules! compare {
                    ($op:ident,$actual:expr,$expected:expr) => {{
                        let (value, flags) = $actual;
                        let exact = $expected;
                        assert_eq!(
                            value.to_decimal().to_string(),
                            exact.to_string(),
                            "{} {x} {y} {mode:?}",
                            stringify!($op)
                        );
                        assert_eq!(
                            flags,
                            cx.clear_status(),
                            "{} {x} {y} {mode:?}",
                            stringify!($op)
                        );
                    }};
                }
                compare!(
                    plus,
                    a.mul_add_mul_round(b, a, a, mode),
                    cx.mul_add_mul(&a, &b, &a, &a)
                );
                compare!(
                    minus,
                    a.mul_sub_mul_round(b, b, a, mode),
                    cx.mul_sub_mul(&a, &b, &b, &a)
                );
                compare!(mul, a.mul_round(b, mode), cx.mul(&a, &b));
                compare!(div, a.div_round(b, mode), cx.div(&a, &b));
                compare!(add, a.add_round(b, mode), cx.add(&a, &b));
                compare!(fma, a.mul_add_round(b, -a, mode), cx.fma(&a, &b, &-a));
            }
        }
    }
}

#[test]
fn wide_products_and_spacing() {
    const CANCEL: (B, Status) = B::MAX.const_mul_sub_mul_round(B::MAX, B::MAX, B::MAX, Floor);
    assert_eq!(CANCEL.0, B::ZERO);
    assert!(CANCEL.0.is_sign_negative());
    assert_eq!(CANCEL.1, Status::CLAMPED);
    const NEXT: Result<D, ConversionError> = D::ONE.next_up_by(1);
    assert_eq!(NEXT.unwrap(), D::ONE.next_up());
    assert_eq!(D::MAX.coefficient_digits(), 70);
    assert_eq!(D::MAX.checked_div_int(D::MAX), Ok(D::ONE));
    assert_eq!(B::MAX.fract().unwrap(), B::ZERO);
    assert_eq!(
        B::MAX.const_cmp_products(B::MAX, B::MAX, B::MAX),
        Some(core::cmp::Ordering::Equal)
    );
}

#[cfg(feature = "alloc")]
#[test]
fn small_stack_merge_and_spill() {
    const EMPTY_SUM: ExactSum<D> = ExactSum::new();
    const EMPTY_DOT: ExactDot<B> = ExactDot::new();
    assert!(size_of::<ExactSum<D>>() <= 320);
    assert!(size_of::<ExactDot<B>>() <= 320);
    std::thread::Builder::new()
        .stack_size(128 << 10)
        .spawn(|| {
            let mut left = EMPTY_SUM;
            let mut right = EMPTY_SUM;
            left.push(D::MAX).unwrap();
            right.push(D::MIN_POSITIVE_SUBNORMAL).unwrap();
            left.merge(&right).unwrap();
            right.merge(&EMPTY_SUM).unwrap();
            let mut copy = left.clone();
            copy.push(D::MIN).unwrap();
            assert_eq!(
                copy.finish_round(HalfEven),
                (D::MIN_POSITIVE_SUBNORMAL, Status::SUBNORMAL)
            );
            assert_eq!(left.finish_round(HalfEven).0, D::MAX);
            assert_eq!(right.len(), 1);

            let mut dot = EMPTY_DOT;
            let tiny = B::MIN_POSITIVE_SUBNORMAL;
            dot.add_product(tiny, tiny).unwrap();
            dot.add_product(B::MAX, B::MAX).unwrap();
            let mut other = EMPTY_DOT;
            other.add_product(B::MIN, B::MAX).unwrap();
            dot.merge(&other).unwrap();
            let (z, flags) = dot.clone().finish_round(Ceiling);
            assert_eq!(z, tiny);
            assert!(flags.contains(Status::UNDERFLOW | Status::INEXACT));
            dot.add_product(-tiny, tiny).unwrap();
            let (z, flags) = dot.finish_round(Floor);
            assert!(z.is_zero() && z.is_sign_negative());
            assert_eq!(flags, Status::CLAMPED);
        })
        .unwrap()
        .join()
        .unwrap();
}

#[cfg(feature = "alloc")]
#[test]
fn growth_and_zero_quantum() {
    let mut sum = ExactSum::<B>::new();
    let mut zeros = ExactSum::<B>::new();
    zeros
        .push(B::parse_quantum("-0e-1500000").unwrap())
        .unwrap();
    assert_eq!(
        zeros.clone().finish_round(HalfEven).0.exponent(),
        -1_500_000
    );
    sum.push(B::ONE).unwrap();
    sum.merge(&zeros).unwrap();
    let (one, flags) = sum.clone().finish_round(HalfEven);
    assert_eq!(one, B::ONE);
    assert_eq!(one.exponent(), -69);
    assert_eq!(flags, Status::ROUNDED);
    let mut inverse = ExactSum::<B>::new();
    for power in [400, -1300, 8000, -18000, 95000, -500000, 1000000] {
        let x = B::ONE.scaleb_round(power, HalfEven).0;
        sum.push(x).unwrap();
        inverse.push(-x).unwrap();
    }
    inverse.merge(&sum).unwrap();
    let (z, f) = inverse.finish_round(HalfEven);
    assert_eq!(z.to_bits(), one.to_bits());
    assert_eq!(f, flags);
}

#[cfg(feature = "alloc")]
#[test]
fn streaming_mean_tracks_window_origin() {
    macro_rules! check {
        ($t:ty) => {{
            let zero = <$t>::parse_quantum("-0e-1500000").unwrap();
            let x = <$t>::ONE.scaleb_round(12000, HalfEven).0;
            for xs in [
                [zero, zero, zero],
                [x, x, zero],
                [x, -x, <$t>::ONE],
                [<$t>::MAX, <$t>::MIN, <$t>::MIN_POSITIVE_SUBNORMAL],
            ] {
                let mut sum = ExactSum::<$t>::new();
                for value in xs {
                    sum.push(value).unwrap();
                }
                for mode in [HalfEven, Floor, Ceiling] {
                    let (got, flags) = sum.mean_round(mode).unwrap();
                    let (want, expected) = <$t>::mean_round(&xs, mode).unwrap();
                    assert_eq!((got.to_bits(), flags), (want.to_bits(), expected));
                }
            }
        }};
    }
    check!(B);
    check!(D);
}

/// Unoptimized division must also fit when the large DPD tables are enabled.
#[test]
fn dpd_division_on_small_stack() {
    let two = D::try_from(2).unwrap();
    let three = D::try_from(3).unwrap();
    let (half, third) = std::thread::Builder::new()
        .stack_size(128 << 10)
        .spawn(move || {
            (
                D::ONE.div_round(two, HalfEven),
                D::ONE.div_round(three, HalfEven),
            )
        })
        .unwrap()
        .join()
        .unwrap();
    assert_eq!(half, (D::parse_exact("0.5").unwrap(), Status::EMPTY));
    assert_eq!(
        third.0,
        D::parse_exact(&format!("0.{}", "3".repeat(70))).unwrap()
    );
    assert_eq!(third.1, Status::INEXACT | Status::ROUNDED);
}
