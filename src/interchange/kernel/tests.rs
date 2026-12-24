use std::{format, string::String, vec::Vec};

use super::{
    Far, Finite, K32, K64, K96, K128, K256, Layout, Limbs, Ordering, Pair, Reciprocal, Rounding,
    Status, Tables, compare, compare_products, encode, far, fused, limbs, product, products,
    quantize, quotient, reciprocals, remainder, scaled, sqrt, sub, sum, total_order,
};
use crate::{Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256};

/// Coefficients at ties, carries and the ends of the precision.
fn coefficients(p: usize) -> Vec<String> {
    let nines = "9".repeat(p);
    let zeros = |n| "0".repeat(n);
    [
        "0".into(),
        "1".into(),
        "5".into(),
        "25".into(),
        format!("1{}", zeros(p - 1)),
        format!("5{}", zeros(p - 1)),
        format!("5{}1", zeros(p - 2)),
        format!("4{}", &nines[1..]),
        format!("{}8", &nines[1..]),
        format!("{}5", zeros(p - 1).replace('0', "3")),
        nines,
    ]
    .into()
}

/// Every kernel result must match the general code in bits and flags.
macro_rules! matches_general {
    ($($test:ident $layout:ident $a:ident $b:ident $p:literal $emax:literal;)+) => {$(
        #[test]
        fn $test() {
            let (p, mut hits) = ($p as i64, [0; 9]);
            let mut exps: Vec<i64> = Vec::new();
            for base in [0, 1 - $emax, 2 - $emax - p, $emax + 1 - p, -$emax / 2] {
                exps.extend([-p - 3, -p - 2, -p - 1, -p, -20, -19, -2, -1, 0, 1, 2, p + 1, p + 2]
                    .map(|d| base + d));
            }
            exps.retain(|e| (2 - $emax - p..=$emax + 1 - p).contains(e));
            let modes = [Rounding::HalfEven, Rounding::HalfUp, Rounding::Floor, Rounding::ZeroFiveUp];
            let coeffs = coefficients($p);
            let pairs = coeffs.iter().flat_map(|x| coeffs.iter().map(move |y| (x, y)));
            for (i, (x, y)) in pairs.enumerate() {
                for (j, (d, e)) in exps.iter().flat_map(|d| exps.iter().map(move |e| (d, e))).enumerate() {
                    // Without optimization, take a sample.
                    if cfg!(debug_assertions) && (i * 5 + j) % 11 != 0 {
                        continue;
                    }
                    let sign = ["", "-"][(i + j) % 2];
                    let a: $a = format!("{sign}{x}e{d}").parse().unwrap();
                    let b: $a = format!("{y}e{e}").parse().unwrap();
                    let (c, mode, minus) = ($b::from(b), modes[(i + j / 2) % 4], j % 3 == 0);
                    macro_rules! same {
                        ($n:literal, $fast:expr, $slow:expr) => {
                            if let Some(z) = $fast {
                                let (z, f) = $a::native(z);
                                let (w, g) = $slow;
                                assert_eq!((z.to_bits(), f), (w.to_bits(), g), "{a} {b} {mode:?}");
                                hits[$n] += 1;
                            }
                        };
                    }
                    let general = c.tag_bits();
                    same!(0, sum::<$layout, _>(a.tagged(), c.tagged(), minus, mode), a.rare_sum(general, minus, mode));
                    same!(1, product::<$layout, _>(a.tagged(), c.tagged(), mode), a.rare_product(general, mode));
                    same!(6, quotient::<$layout, _>(a.tagged(), c.tagged(), mode), a.rare_quotient(general, mode));
                    same!(7, remainder::<$layout, _>(a.tagged(), c.tagged()), a.rare_remainder(general, mode));
                    let square = b.mul_round(b, mode).0;
                    for x in [a.abs(), $a::from(square)] {
                        same!(8, sqrt::<$layout, _>(x.tagged(), mode), x.rare_sqrt(mode));
                    }
                    same!(3, scaled::<$layout, _>(a.tagged(), e - d), a.rare_scaleb((e - d) as i32, mode));
                    same!(4, quantize::<$layout, _>(a.tagged(), -e, mode), a.rare_quantize(-e, mode));
                    if let Some(z) = compare::<$layout, _>(a.tagged(), c.tagged()) {
                        assert_eq!(Some(z), a.rare_compare(b), "{a} {b}");
                        hits[2] += 1;
                    }
                    // The second operand is positive, so negate both for
                    // the reversed order.
                    for (a, b) in [(a, b), (-a, -b), (a.abs(), b)] {
                        let z = total_order::<$layout, _>(a.tagged(), $b::from(b).tagged());
                        assert_eq!(z, Some(a.rare_total_order(b)), "{a} {b}");
                        hits[5] += 1;
                    }
                }
            }
            assert!(hits.iter().all(|n| *n > if cfg!(debug_assertions) { 900 } else { 10_000 }), "{hits:?}");
        }
    )+};
}
matches_general! {
    decimal32 K32 Bid32 Dpd32 7 96;
    densely_packed32 K32 Dpd32 Bid32 7 96;
    decimal64 K64 Bid64 Dpd64 16 384;
    densely_packed64 K64 Dpd64 Bid64 16 384;
    decimal96 K96 Bid96 Dpd96 25 1536;
    densely_packed96 K96 Dpd96 Bid96 25 1536;
    decimal128 K128 Bid128 Dpd128 34 6144;
    densely_packed128 K128 Dpd128 Bid128 34 6144;
    decimal256 K256 Bid256 Dpd256 70 1_572_864;
    densely_packed256 K256 Dpd256 Bid256 70 1_572_864;
}

/// Products beside a third and a fourth operand at every distance that
/// selects another path, with cancellation and the exponent limits.
macro_rules! fused_matches_general {
    ($($test:ident $layout:ident $a:ident $b:ident $p:literal $emax:literal;)+) => {$(
        #[test]
        fn $test() {
            let (p, mut hits) = ($p as i64, [0; 3]);
            let modes = [Rounding::HalfEven, Rounding::HalfDown, Rounding::Floor, Rounding::ZeroFiveUp];
            let coeffs = coefficients($p);
            let gaps = [-2 * p - 2, -2 * p, -p - 2, -p, -p + 1, -1, 0, 1, p - 1, p + 1, p + 2,
                p + 3, 2 * p - 1, 2 * p, 2 * p + 1, 2 * p + 2, 3 * p + 2];
            let bases = [0, 2 - $emax - p, 2 - $emax, $emax - 3 * p, $emax + 1 - p];
            let mut i = 0usize;
            for x in &coeffs {
                for y in &coeffs {
                    for z in &coeffs {
                        for (gap, base) in gaps.iter().flat_map(|g| bases.iter().map(move |b| (g, b))) {
                            i += 1;
                            let sign = |n: u32| ["", "-"][i >> n & 1];
                            let e = base + gap;
                            let in_range = 2 - $emax - p..=$emax + 1 - p;
                            if !in_range.contains(&e) {
                                continue;
                            }
                            let a: $a = format!("{}{x}e{}", sign(0), base / 2).parse().unwrap();
                            let b: $a = format!("{y}e{}", base - base / 2).parse().unwrap();
                            let c: $a = format!("{}{z}e{e}", sign(1)).parse().unwrap();
                            let d: $a = coeffs[i % coeffs.len()].parse().unwrap();
                            let (m, mode, minus) = ($b::from(b), modes[(i / 4) % 4], i % 3 == 0);
                            let [t, u, v, w] = [a.tagged(), m.tagged(), c.tagged(), d.tagged()];
                            let rest = [m.tag_bits(), c.tag_bits(), d.tag_bits()];
                            if let Some(z) = fused::<$layout, _>(t, u, v, mode) {
                                let (z, f) = $a::native(z);
                                let (w, g) = a.rare_fused(rest[0], rest[1], mode);
                                assert_eq!((z.to_bits(), f), (w.to_bits(), g), "{a} * {b} + {c} {mode:?}");
                                hits[0] += 1;
                            }
                            if let Some(z) = products::<$layout, _>([t, u, v, w], minus, mode) {
                                let (z, f) = $a::native(z);
                                let (w, g) = a.rare_products(rest, minus, mode);
                                assert_eq!((z.to_bits(), f), (w.to_bits(), g), "{a} * {b}, {c} * {d} {minus} {mode:?}");
                                hits[1] += 1;
                            }
                            let z = compare_products::<$layout, _>([t, u, v, w]);
                            assert_eq!(z, a.rare_compare_products(rest), "{a} * {b}, {c} * {d}");
                            hits[2] += 1;
                        }
                    }
                }
            }
            assert!(hits.iter().all(|n| *n > 20_000), "{hits:?}");
        }
    )+};
}
fused_matches_general! {
    fused32 K32 Bid32 Dpd32 7 96;
    fused_densely_packed32 K32 Dpd32 Bid32 7 96;
    fused64 K64 Bid64 Dpd64 16 384;
    fused_densely_packed64 K64 Dpd64 Bid64 16 384;
    fused96 K96 Bid96 Dpd96 25 1536;
    fused_densely_packed96 K96 Dpd96 Bid96 25 1536;
    fused128 K128 Bid128 Dpd128 34 6144;
    fused_densely_packed128 K128 Dpd128 Bid128 34 6144;
    fused256 K256 Bid256 Dpd256 70 1_572_864;
    fused_densely_packed256 K256 Dpd256 Bid256 70 1_572_864;
}

// Assert that these cases stay in the limb kernel. The general
// oracle independently selects infinity or maximum finite and flags.
#[test]
fn boundary_sums() {
    macro_rules! check {
        ($ty:ident, $layout:ident) => {{
            let t = $ty::MIN_POSITIVE_SUBNORMAL;
            let n = $ty::MIN_POSITIVE;
            let top = $ty::MAX;
            let ulp: $ty = format!("1e{}", $layout::TOP - $layout::BIAS)
                .parse()
                .unwrap();
            let half: $ty = format!("5e{}", $layout::TOP - $layout::BIAS - 1)
                .parse()
                .unwrap();
            for (a, b) in [
                (t, t),
                (n, -t),
                (n, t),
                (t, -t),
                (top, top),
                (top, ulp),
                (top, half),
                (top, -half),
            ] {
                for r in [
                    Rounding::HalfEven,
                    Rounding::HalfUp,
                    Rounding::HalfDown,
                    Rounding::Floor,
                    Rounding::Ceiling,
                    Rounding::Up,
                    Rounding::Down,
                    Rounding::ZeroFiveUp,
                ] {
                    for (x, y) in [(a, b), (-a, -b)] {
                        let got = sum::<$layout, _>(x.tagged(), y.tagged(), false, r).unwrap();
                        let (z, f) = $ty::native(got);
                        let (w, g) = x.rare_sum(y.tag_bits(), false, r);
                        assert_eq!((z.to_bits(), f), (w.to_bits(), g), "{x} + {y} {r:?}");
                    }
                }
            }
        }};
    }
    check!(Bid32, K32);
    check!(Dpd32, K32);
    check!(Bid64, K64);
    check!(Dpd64, K64);
    check!(Bid96, K96);
    check!(Dpd96, K96);
    check!(Bid128, K128);
    check!(Dpd128, K128);
    check!(Bid256, K256);
    check!(Dpd256, K256);
}

// Building 144 reciprocals of 512 bits exceeds the lint's step count.
#[allow(long_running_const_eval)]
mod wide {
    use super::{Far, Layout, Limbs, Pair, Reciprocal, Tables, far, reciprocals};
    crate::limbs::tables!(8, 309, 155);
    layouts!(8, 142, 142: K512 512);
}
use wide::K512;
crate::limbs::tables!(3, 116, 58);
layouts!(3, 43, 52: K160 160, K192 192);

/// Give an operation its own stack frame. Without optimization a frame
/// that inlines all of them exceeds the stack of a test thread.
#[inline(never)]
fn apart<R>(f: impl FnOnce() -> R) -> R {
    f()
}

/// The layouts that no public type uses yet follow the same rules.
fn unused_width<T: Layout<N>, const N: usize>() {
    let one = |exp: i64, coeff: [u64; N]| Finite::<N> {
        neg: false,
        exp: exp + T::BIAS,
        coeff,
    };
    for dpd in [false, true] {
        let word = |x| (encode::<T, N>(x, dpd), dpd);
        let most = sub(T::LIMIT, limbs::word(1), false).0;
        // (10^P - 1)² = 10^2P - 2 × 10^P + 1 rounds to 99…98 × 10^P.
        let (z, f) = apart(|| {
            apart(|| product::<T, N>(word(one(0, most)), word(one(0, most)), Rounding::HalfEven))
        })
        .unwrap();
        assert_eq!(
            z,
            word(one(T::P as i64, sub(most, limbs::word(1), false).0)).0
        );
        assert!(f.contains(Status::INEXACT));
        // 99…9 + 0.5 is a tie that carries into the next decade.
        let half = word(one(-1, limbs::word(5)));
        let (z, _) =
            apart(|| sum::<T, N>(word(one(0, most)), half, false, Rounding::HalfEven)).unwrap();
        assert_eq!(z, word(one(1, T::DECADE)).0);
        // Only the exact square leaves its last digit: (10^P - 1)² minus
        // (10^P - 2) × 10^P is one.
        let next = word(one(T::P as i64, sub(most, limbs::word(1), false).0));
        let [a, b] = [word(one(0, most)), word(one(0, limbs::word(1)))];
        let (z, f) = apart(|| products::<T, N>([a, a, next, b], true, Rounding::HalfEven)).unwrap();
        assert_eq!((z, f), (b.0, Status::EMPTY));
        assert_eq!(
            apart(|| compare_products::<T, N>([a, a, next, b])),
            Some(Ordering::Greater)
        );
        // A distant product breaks the tie of an exact half, or moves a
        // power of ten into the decade below.
        let tiny = one(-3 * T::P as i64, limbs::word(5));
        let tiny = word(tiny);
        let big = word(one(0, T::DECADE));
        let minus = word(Finite {
            neg: true,
            ..one(0, limbs::word(1))
        });
        let (z, _) = apart(|| fused::<T, N>(tiny, minus, big, Rounding::Down)).unwrap();
        assert_eq!(z, word(one(-1, most)).0);
        let (z, _) = apart(|| fused::<T, N>(tiny, b, big, Rounding::Up)).unwrap();
        assert_eq!(
            z,
            word(one(0, limbs::add(T::DECADE, limbs::word(1), false).0)).0
        );
        // 1 / 8 loses its zeros, and three times 1 / 3 is all nines.
        let digit = |n| word(one(0, limbs::word(n)));
        assert_eq!(
            apart(|| quotient::<T, N>(a, a, Rounding::Up)),
            Some((b.0, Status::EMPTY))
        );
        assert_eq!(
            apart(|| quotient::<T, N>(b, digit(8), Rounding::Up)),
            Some((word(one(-3, limbs::word(125))).0, Status::EMPTY))
        );
        let (z, f) = apart(|| quotient::<T, N>(b, digit(3), Rounding::Down)).unwrap();
        assert!(f.contains(Status::INEXACT));
        assert_eq!(
            apart(|| product::<T, N>((z, dpd), digit(3), Rounding::Up)),
            Some((word(one(-(T::P as i64), most)).0, Status::EMPTY))
        );
        // A short square, both neighbors of the root of two, and an odd
        // exponent, which is halved downward.
        let ten = word(one(-1, limbs::word(10)));
        assert_eq!(
            apart(|| sqrt::<T, N>(digit(144), Rounding::Up)),
            Some((digit(12).0, Status::EMPTY))
        );
        for (mode, order) in [
            (Rounding::Down, Ordering::Less),
            (Rounding::Up, Ordering::Greater),
        ] {
            let (z, f) = apart(|| sqrt::<T, N>(digit(2), mode)).unwrap();
            assert!(f.contains(Status::INEXACT));
            let z = (z, dpd);
            assert_eq!(
                apart(|| compare_products::<T, N>([z, z, digit(2), b])),
                Some(order)
            );
        }
        assert_eq!(
            apart(|| sqrt::<T, N>(ten, Rounding::Up)),
            Some((ten.0, Status::EMPTY))
        );
        assert_eq!(apart(|| sqrt::<T, N>(minus, Rounding::Up)), None);
        // 10^P leaves one when divided by 10^P - 1.
        let power = word(one(1, T::DECADE));
        assert_eq!(
            apart(|| remainder::<T, N>(power, a)),
            Some((b.0, Status::EMPTY))
        );
        // Rounding the first digit away, and the order of 1.0 and 1.
        let ten = word(one(-1, limbs::word(10)));
        let (z, f) = apart(|| quantize::<T, N>(half, 0, Rounding::HalfUp)).unwrap();
        assert_eq!(z, b.0);
        assert!(f.contains(Status::INEXACT));
        assert_eq!(
            apart(|| quantize::<T, N>(ten, 0, Rounding::Down)),
            Some((b.0, Status::ROUNDED))
        );
        assert_eq!(apart(|| quantize::<T, N>(a, 1, Rounding::Down)), None);
        assert_eq!(apart(|| total_order::<T, N>(ten, b)), Some(Ordering::Less));
        assert_eq!(
            apart(|| total_order::<T, N>(a, ten)),
            Some(Ordering::Greater)
        );
        assert_eq!(
            apart(|| scaled::<T, N>(ten, 1)),
            Some((word(one(0, limbs::word(10))).0, Status::EMPTY))
        );
        // Exact cancellation, and a distant tail below one unit.
        let (z, f) = apart(|| {
            apart(|| {
                sum::<T, N>(
                    word(one(3, most)),
                    word(one(3, most)),
                    true,
                    Rounding::HalfEven,
                )
            })
        })
        .unwrap();
        assert_eq!((z, f), (word(one(3, [0; N])).0, Status::EMPTY));
        let far = word(one(-200, limbs::word(7)));
        let (z, _) =
            apart(|| sum::<T, N>(word(one(0, most)), far, false, Rounding::Ceiling)).unwrap();
        assert_eq!(z, word(one(1, T::DECADE)).0);
        assert_eq!(
            apart(|| compare::<T, N>(word(one(0, most)), far)),
            Some(Ordering::Greater)
        );
    }
}

#[test]
fn unused_widths() {
    assert_eq!((K512::P, K512::W, K512::EMAX), (142, 38, 3 << 35i64));
    assert_eq!((K160::P, K192::P), (43, 52));
    unused_width::<K160, 3>();
    unused_width::<K192, 3>();
    unused_width::<K512, 8>();
}
