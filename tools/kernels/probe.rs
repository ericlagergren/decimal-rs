//! Downstream kernel measurements. Compile this exact file against both revisions.
use std::{env, fmt::Debug, hint::black_box as bb, mem::size_of, time::Instant};

#[cfg(count)]
#[path = "../noalloc/src/counter.rs"]
mod counter;
#[cfg(plan_probe)]
mod plans;
use decimal::{
    Bid128 as D, Bid256 as W, Dpd128 as Packed, ExactDot, ExactSum, ExactVariance, Fixed256,
    Numeric, Population, Rational256, Rounding::HalfEven,
};

const ONE: D = D::ONE.const_div(D::ONE);
const ZERO: D = D::ONE.const_rem(D::ONE);

fn measure<X: Copy, Y: Debug>(name: &str, xs: &[X], cycles: usize, f: impl FnMut(X) -> Y) {
    measure_after(name, xs, cycles, || {}, f);
}

fn measure_after<X: Copy, Y: Debug>(
    name: &str,
    xs: &[X],
    cycles: usize,
    prepare: impl FnOnce(),
    mut f: impl FnMut(X) -> Y,
) {
    // Validate every output outside the timed loop, including flags and errors.
    let mut fingerprint = 0xcbf29ce484222325u64;
    for &x in xs {
        for b in format!("{:?}\n", f(bb(x))).bytes() {
            fingerprint = (fingerprint ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    prepare();
    #[cfg(count)]
    let start = {
        use std::sync::atomic::Ordering::Relaxed;
        let live = counter::LIVE.load(Relaxed);
        counter::PEAK.store(live, Relaxed);
        (counter::calls(), live)
    };
    let t = Instant::now();
    for _ in 0..cycles {
        for &x in xs {
            let _ = bb(f(bb(x)));
        }
    }
    let elapsed = t.elapsed().as_nanos();
    #[cfg(count)]
    let (allocs, peak) = (
        counter::calls() - start.0,
        counter::PEAK
            .load(std::sync::atomic::Ordering::Relaxed)
            .saturating_sub(start.1),
    );
    #[cfg(count)]
    assert_eq!(
        counter::LIVE.load(std::sync::atomic::Ordering::Relaxed),
        start.1,
        "{name} retained memory after the loop"
    );
    #[cfg(not(count))]
    let (allocs, peak) = (0, 0);
    println!(
        "{name},{},{elapsed},{fingerprint:016x},{allocs},{peak}",
        xs.len() * cycles
    );
}

fn next(s: &mut u128) -> u128 {
    *s = s
        .wrapping_mul(47026247687942121848144207491837523525)
        .wrapping_add(1);
    *s
}

fn numeric<const P: i16>(s: &mut u128)
where
    (): decimal::NumericPrecision<P>,
{
    for scale in [1, 2] {
        let limit = 10i128.pow(P as u32) / scale;
        let mut value = || {
            Numeric::<P, 2>::from_i128((next(s) % (2 * limit - 1) as u128) as i128 - limit + 1)
                .unwrap()
        };
        let xs: Vec<_> = (0..2048).map(|_| (value(), value())).collect();
        let tag = if scale == 1 { "mixed" } else { "fit" };
        measure(&format!("numeric{P}-{tag}-add"), &xs, 128, |(x, y)| {
            x.checked_add(y)
        });
        measure(&format!("numeric{P}-{tag}-sub"), &xs, 128, |(x, y)| {
            x.checked_sub(y)
        });
    }
}

fn scalar(s: &mut u128) {
    assert_eq!((ONE, ZERO), (D::ONE, D::ZERO));
    for (name, lo, width) in [
        ("short", 1, 999),
        ("full", 10u128.pow(33), 9 * 10u128.pow(33)),
    ] {
        let mut val = || (lo + next(s) % width).to_string().parse::<D>().unwrap();
        let xs: Vec<_> = (0..512).map(|_| (val(), val())).collect();
        let ys: Vec<(Packed, Packed)> = xs
            .iter()
            .map(|(a, b)| {
                (
                    a.to_string().parse().unwrap(),
                    b.to_string().parse().unwrap(),
                )
            })
            .collect();
        macro_rules! run {
            ($kind:literal,$data:expr) => {{
                for &(a, b) in $data {
                    assert_eq!((a % b).to_bits(), a.const_rem(b).to_bits());
                    assert_eq!((a / b).to_bits(), a.const_div(b).to_bits());
                }
                measure(&format!("{}-{name}-rem", $kind), $data, 16, |(a, b)| {
                    (a % b).to_bits()
                });
                measure(
                    &format!("{}-{name}-const-rem", $kind),
                    $data,
                    16,
                    |(a, b)| a.const_rem(b).to_bits(),
                );
                measure(
                    &format!("{}-{name}-rem-round", $kind),
                    $data,
                    16,
                    |(a, b)| a.rem_round(b, HalfEven),
                );
                measure(
                    &format!("{}-{name}-const-rem-round", $kind),
                    $data,
                    16,
                    |(a, b)| a.const_rem_round(b, HalfEven),
                );
                measure(&format!("{}-{name}-div", $kind), $data, 16, |(a, b)| {
                    (a / b).to_bits()
                });
                measure(
                    &format!("{}-{name}-const-div-round", $kind),
                    $data,
                    16,
                    |(a, b)| a.const_div_round(b, HalfEven),
                );
                measure(
                    &format!("{}-{name}-const-div", $kind),
                    $data,
                    16,
                    |(a, b)| a.const_div(b).to_bits(),
                );
            }};
        }
        run!("bid", &xs);
        run!("dpd", &ys);
        measure(
            &format!("mixed-{name}-div"),
            &xs.iter()
                .zip(&ys)
                .map(|(a, b)| (a.0, b.1))
                .collect::<Vec<_>>(),
            16,
            |(a, b)| a.div_round(b, HalfEven),
        );
        measure(&format!("control-{name}-mul"), &xs, 16, |(a, b)| {
            (a * b).to_bits()
        });
    }
    for arg in [
        "1.25", "8.25", "10.25", "12.25", "16.25", "24.25", "32.25", "65.25",
    ] {
        let xs = [arg.parse::<D>().unwrap()];
        measure(&format!("erfc-{arg}"), &xs, 10, |a| {
            a.try_erfc().unwrap().to_bits()
        });
        measure(&format!("const-erfc-{arg}"), &xs, 10, |a| {
            a.const_try_erfc().unwrap().to_bits()
        });
    }
}

fn reductions() {
    for groups in [1, 2, 4, 8, 16] {
        let gap = if groups == 16 { 300 } else { 600 };
        let xs: Vec<D> = (0..256)
            .map(|i| {
                format!("{}e{}", 1 + i % 9, gap * (i % groups - groups / 2))
                    .parse()
                    .unwrap()
            })
            .collect();
        let slice = |x: &[D]| {
            let (v, f) = D::variance_round(x, Population::Entire, HalfEven).unwrap();
            assert!(v.is_finite());
            (v.to_bits(), f)
        };
        let stream = |x: &[D]| {
            let mut state = ExactVariance::<D, 16>::new();
            for &y in x {
                state.push(y).unwrap();
            }
            let (v, f) = state.variance_round(Population::Entire, HalfEven).unwrap();
            (v.to_bits(), f)
        };
        assert_eq!(slice(&xs), stream(&xs));
        let ys: Vec<_> = xs.iter().rev().copied().collect();
        let repeat = if groups == 1 { 64 } else { 2 };
        measure(
            &format!("std-dev-{groups}"),
            &[xs.as_slice()],
            repeat,
            |x| {
                let (v, f) = D::std_dev_round(x, Population::Entire, HalfEven).unwrap();
                (v.to_bits(), f)
            },
        );
        measure(
            &format!("covariance-{groups}"),
            &[(xs.as_slice(), ys.as_slice())],
            repeat,
            |(x, y)| {
                let (v, f) = D::covariance_round(x, y, Population::Entire, HalfEven).unwrap();
                (v.to_bits(), f)
            },
        );
        measure(
            &format!("variance-{groups}"),
            &[xs.as_slice()],
            if groups == 1 { 64 } else { 2 },
            slice,
        );
        measure(&format!("stream-{groups}"), &[xs.as_slice()], 16, stream);
    }
}

fn wide() {
    // x=n/d, y=m/d. The quotient is n/m and the remainder always fits.
    let d = [0, 0, 0, 1 << 63];
    let a = Rational256::new(Fixed256::MAX, d).unwrap();
    for bits in [
        1, 2, 64, 128, 192, 224, 239, 242, 243, 244, 245, 248, 254, 255,
    ] {
        let mut words = [1, 0, 0, 0];
        words[(bits - 1) / 64] |= 1 << ((bits - 1) % 64);
        let b = Rational256::new(Fixed256::from_raw(words), d).unwrap();
        measure(&format!("rational-rem-{bits}"), &[(a, b)], 512, |(x, y)| {
            x.checked_rem(y).unwrap()
        });
    }
}

// Keep the workload constant across the core-only API migration.
#[cfg(bounded_storage)]
type Dot = decimal::SparseDot<W>;
#[cfg(bounded_storage)]
type Sum = decimal::SparseSum<W>;
#[cfg(not(bounded_storage))]
type Dot = ExactDot<W>;
#[cfg(not(bounded_storage))]
type Sum = ExactSum<W>;

#[inline(never)]
fn lifecycle() {
    let mut dot = Dot::new();
    dot.add_product(bb(W::ONE), bb(W::ONE)).unwrap();
    let other = dot.clone();
    dot.merge(bb(&other)).unwrap();
    assert_eq!(dot.finish_round(HalfEven).0, W::ONE + W::ONE);
}

#[cfg(feature = "alloc")]
fn transforms(s: &mut u128) {
    use decimal::{Context, Decimal};
    for n in [512, 1024, 8192, 8307, 10240, 10241] {
        let mut value = || {
            (0..19 * n)
                .map(|_| char::from(b'1' + (next(s) % 9) as u8))
                .collect::<String>()
                .parse::<Decimal>()
                .unwrap()
        };
        let a = value();
        let b = value();
        let mut cx = Context::new(40 * n).unwrap();
        measure(&format!("mul-{n}"), &[(&a, &b)], 2, |(x, y)| cx.mul(x, y));
        measure(&format!("square-{n}"), &[&a], 2, |x| cx.mul(x, x));
    }
}

/// Exercise both sparse and dense exponent bits. The quotient must fit
/// the context and the shift must exceed 64 times the divisor precision.
#[cfg(feature = "alloc")]
fn scratch(s: &mut u128) {
    use decimal::{Context, Decimal};
    for n in [1, 4, 16, 48, 128, 384, 1024] {
        let mut digits = || {
            (0..19 * n)
                .map(|_| char::from(b'1' + (next(s) % 9) as u8))
                .collect::<String>()
        };
        let a = digits();
        let x: Decimal = a.parse().unwrap();
        let y: Decimal = digits().parse().unwrap();
        let mut cx = Context::new(2_200_000).unwrap();
        for (label, shift) in [("sparse", 2_097_153), ("dense", 2_097_151)] {
            let shifted: Decimal = format!("{a}e{shift}").parse().unwrap();
            measure(
                &format!("residue-{label}-{n}"),
                &[(&shifted, &y)],
                (256 / n).max(2),
                |(x, y)| {
                    let r = cx.rem(x, y);
                    assert!(r.is_finite());
                    (r, cx.status())
                },
            );
        }
        let mut cx = Context::new(38 * n).unwrap();
        let two = Decimal::from(2u32);
        let reps = (100_000 / (n * n)).clamp(2, 2048);
        measure(&format!("mul-control-{n}"), &[(&x, &y)], reps, |(a, b)| {
            cx.mul(a, b)
        });
        measure(&format!("pow2-control-{n}"), &[&x], reps, |a| {
            cx.pow(a, &two)
        });
    }
}

/// A resize replaces the old allocation exactly once. Check the counter
/// in the single-threaded probe before recording any measurements.
#[cfg(count)]
fn check_counter() {
    use std::sync::atomic::Ordering::Relaxed;

    let start = counter::LIVE.load(Relaxed);
    counter::PEAK.store(start, Relaxed);
    let mut bytes = bb(vec![0u8; 16]);
    bytes.reserve_exact(bb(1024));
    let capacity = bb(&bytes).capacity();
    assert_eq!(counter::LIVE.load(Relaxed), start + capacity);
    assert_eq!(counter::PEAK.load(Relaxed), start + capacity);
    bytes.shrink_to_fit();
    assert_eq!(counter::LIVE.load(Relaxed), start + bb(&bytes).capacity());
    assert_eq!(counter::PEAK.load(Relaxed), start + capacity);
    drop(bytes);
    assert_eq!(counter::LIVE.load(Relaxed), start);
}

fn main() {
    #[cfg(count)]
    check_counter();
    let mut args = env::args().skip(1);
    let op = args.next().unwrap();
    let mut s = args.next().unwrap().parse().unwrap();
    match op.as_str() {
        "sizes" => println!(
            "{},{},{},{}",
            size_of::<ExactSum<D>>(),
            size_of::<ExactDot<D>>(),
            size_of::<Sum>(),
            size_of::<Dot>()
        ),
        "stack" => std::thread::Builder::new()
            .stack_size(s as usize)
            .spawn(lifecycle)
            .unwrap()
            .join()
            .unwrap(),
        "storage" => std::thread::Builder::new()
            .stack_size(32 << 20)
            .spawn(|| {
                measure("dot256-lifecycle", &[()], 8, |()| lifecycle());
                measure("sum256-lifecycle", &[W::MIN_POSITIVE_SUBNORMAL], 8, |v| {
                    let mut sum = Sum::new();
                    for x in [bb(W::MAX), v, bb(W::MIN)] {
                        sum.push(x).unwrap();
                    }
                    let (z, flags) = sum.finish_round(HalfEven);
                    assert_eq!(z, v);
                    (z.to_bits(), flags)
                });
            })
            .unwrap()
            .join()
            .unwrap(),
        "scalar" => scalar(&mut s),
        "numeric" => {
            numeric::<1>(&mut s);
            numeric::<8>(&mut s);
            numeric::<9>(&mut s);
            numeric::<10>(&mut s);
            numeric::<17>(&mut s);
            numeric::<18>(&mut s);
            numeric::<19>(&mut s);
        }
        "moments" => reductions(),
        "wide" => wide(),
        #[cfg(feature = "alloc")]
        "ntt" => transforms(&mut s),
        #[cfg(feature = "alloc")]
        "scratch" => scratch(&mut s),
        #[cfg(plan_probe)]
        "plans" => plans::run(&mut s),
        _ => panic!("unknown suite"),
    }
}
