use std::format;

use super::{
    Finite, K32, K64, K96, K128, K256, Layout, Ordering, Rounding, Status, compare,
    compare_products, encode, fused, layouts, limbs, product, products, quantize, quotient,
    remainder, scaled, sqrt, sub, sum, total_order,
};
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256,
    interchange::reference::{Case, MODES, Number, Word},
};

/// Compare a result with the reference in bits and flags. Take it from
/// the public method if the kernel declines, and count both cases.
macro_rules! same {
    ($counts:expr, $m:ident $a:ident $case:expr, $fast:expr, $public:expr, $want:expr) => {{
        let (z, f) = match $fast {
            Some(z) => {
                $counts.0 += 1;
                $a::native(z)
            }
            None => {
                $counts.1 += 1;
                $public
            }
        };
        assert_eq!((z.raw(), f), $m.expect::<$a>($want), "{:?}", $case);
    }};
}

/// Every operation with one or two operands.
macro_rules! matches_reference {
    ($($test:ident $layout:ident $a:ident $b:ident;)+) => {$(
        #[test]
        fn $test() {
            let (m, mut hits) = ($a::model(), [(0, 0); 9]);
            for case in m.pairs() {
                let Case { args: [x, y], minus, mode } = case;
                let (a, b): ($a, $a) = (m.write(x), m.write(y));
                let c: $b = m.write(y);
                same!(hits[0], m $a case, sum::<$layout, _>(a.tagged(), c.tagged(), minus, mode),
                    if minus { a.sub_round(c, mode) } else { a.add_round(c, mode) }, m.add(x, y, minus, mode));
                same!(hits[1], m $a case, product::<$layout, _>(a.tagged(), c.tagged(), mode),
                    a.mul_round(c, mode), m.multiply(x, y, mode));
                same!(hits[6], m $a case, quotient::<$layout, _>(a.tagged(), c.tagged(), mode),
                    a.div_round(c, mode), m.divide(x, y, mode));
                same!(hits[7], m $a case, remainder::<$layout, _>(a.tagged(), c.tagged()),
                    a.rem_round(c, mode), m.remainder(x, y, mode));
                let square = m.multiply(y, y, mode).0;
                for x in [x.abs(), square] {
                    let a: $a = m.write(x);
                    same!(hits[8], m $a case, sqrt::<$layout, _>(a.tagged(), mode), a.sqrt_round(mode), m.sqrt(x, mode));
                }
                let (Number::Finite { exp: d, .. }, Number::Finite { exp: e, .. }) = (x, y) else {
                    unreachable!("the pairs are finite");
                };
                same!(hits[3], m $a case, scaled::<$layout, _>(a.tagged(), e - d),
                    a.scaleb_round((e - d) as i32, mode), m.scaleb(x, e - d, mode));
                same!(hits[4], m $a case, quantize::<$layout, _>(a.tagged(), -e, mode),
                    a.quantize_round(-e, mode), m.quantize(x, -e, mode));
                assert_eq!(compare::<$layout, _>(a.tagged(), c.tagged()), m.compare(x, y), "{case:?}");
                hits[2].0 += 1;
                // The second operand is positive, so negate both for
                // the reversed order.
                for (x, y, a, b) in [(x, y, a, b), (x.negated(), y.negated(), -a, -b), (x.abs(), y, a.abs(), b)] {
                    let z = total_order::<$layout, _>(a.tagged(), $b::from(b).tagged());
                    assert_eq!(z, Some(m.total_order(x, y)), "{x:?} {y:?}");
                    hits[5].0 += 1;
                }
            }
            let least = if cfg!(debug_assertions) { 900 } else { 10_000 };
            assert!(hits.iter().all(|n| n.0 > least), "{hits:?}");
            // Sums stay in the kernel. Comparisons have no other path.
            assert!([1, 3, 4, 6, 7, 8].iter().all(|i| hits[*i].1 > 1000), "{hits:?}");
        }
    )+};
}
matches_reference! {
    decimal32 K32 Bid32 Dpd32;
    densely_packed32 K32 Dpd32 Bid32;
    decimal64 K64 Bid64 Dpd64;
    densely_packed64 K64 Dpd64 Bid64;
    decimal96 K96 Bid96 Dpd96;
    densely_packed96 K96 Dpd96 Bid96;
    decimal128 K128 Bid128 Dpd128;
    densely_packed128 K128 Dpd128 Bid128;
    decimal256 K256 Bid256 Dpd256;
    densely_packed256 K256 Dpd256 Bid256;
}

/// Products beside a third and a fourth operand.
macro_rules! fused_matches_reference {
    ($($test:ident $layout:ident $a:ident $b:ident;)+) => {$(
        #[test]
        fn $test() {
            let (m, mut hits) = ($a::model(), [(0, 0); 3]);
            for case in m.products_of_four() {
                let Case { args: [x, y, z, w], minus, mode } = case;
                let (a, [b, c, d]) = (m.write::<$a>(x), [y, z, w].map(|x| m.write::<$b>(x)));
                let [t, u, v, s] = [a.tagged(), b.tagged(), c.tagged(), d.tagged()];
                same!(hits[0], m $a case, fused::<$layout, _>(t, u, v, mode),
                    a.mul_add_round(b, c, mode), m.fused(x, y, z, mode));
                same!(hits[1], m $a case, products::<$layout, _>([t, u, v, s], minus, mode),
                    if minus { a.mul_sub_mul_round(b, c, d, mode) } else { a.mul_add_mul_round(b, c, d, mode) },
                    m.products(case.args, minus, mode));
                let order = compare_products::<$layout, _>([t, u, v, s]);
                assert_eq!(order, m.compare_products(case.args), "{case:?}");
                hits[2].0 += 1;
            }
            let least = if cfg!(debug_assertions) { 2_000 } else { 20_000 };
            assert!(hits.iter().all(|n| n.0 > least), "{hits:?}");
            assert!(hits[..2].iter().all(|n| n.1 > 100), "{hits:?}");
        }
    )+};
}
fused_matches_reference! {
    fused32 K32 Bid32 Dpd32;
    fused_densely_packed32 K32 Dpd32 Bid32;
    fused64 K64 Bid64 Dpd64;
    fused_densely_packed64 K64 Dpd64 Bid64;
    fused96 K96 Bid96 Dpd96;
    fused_densely_packed96 K96 Dpd96 Bid96;
    fused128 K128 Bid128 Dpd128;
    fused_densely_packed128 K128 Dpd128 Bid128;
    fused256 K256 Bid256 Dpd256;
    fused_densely_packed256 K256 Dpd256 Bid256;
}

/// Products on both sides of the one-word and precision cutoffs.
#[test]
fn short_products() {
    macro_rules! check {
        ($ty:ident, $layout:ident) => {{
            let m = $ty::model();
            let word: $ty = u64::MAX.to_string().parse().unwrap();
            let next: $ty = (1u128 << 64).to_string().parse().unwrap();
            let power = |e: i64| format!("1e{e}").parse::<$ty>().unwrap();
            let a: $ty = format!("1{}", "0".repeat($layout::P / 2)).parse().unwrap();
            let b: $ty = format!("1{}", "0".repeat($layout::P.div_ceil(2)))
                .parse()
                .unwrap();
            for (x, y) in [
                (word, -word),
                (next, word),
                (a, b),
                (-$ty::ZERO, word),
                ($ty::MIN_POSITIVE_SUBNORMAL, word),
                (power($layout::NORMAL), word),
                (power($layout::HIGH), word),
                (power($layout::HIGH), power(1)),
            ] {
                for r in MODES {
                    let want = m.expect::<$ty>(m.multiply(m.read(x), m.read(y), r));
                    let (z, f) = x.mul_round(y, r);
                    assert_eq!((z.raw(), f), want, "{x} * {y} {r:?}");
                }
            }
        }};
    }
    check!(Bid96, K96);
    check!(Bid128, K128);
    check!(Bid256, K256);
}

/// Align a full product with an addend or a second product. Exercise
/// the transition between the narrow and wide remainder tables.
#[test]
fn product_alignment() {
    macro_rules! check {
        ($ty:ident, $layout:ident) => {{
            let m = $ty::model();
            let digits = "9".repeat($layout::P);
            let a: $ty = digits.parse().unwrap();
            let p = $layout::P;
            let end = $layout::CUT.len();
            for gap in [1, 2, p, p + 1, p + 2, end, end + 1] {
                let c: $ty = format!("{digits}e{gap}").parse().unwrap();
                for r in MODES {
                    for c in [c, -c] {
                        let (x, y) = (m.read(a), m.read(c));
                        let want = m.expect::<$ty>(m.fused(x, x, y, r));
                        let (z, f) = a.mul_add_round(a, c, r);
                        assert_eq!((z.raw(), f), want, "{a}² + {c} {r:?}");
                        let want = m.expect::<$ty>(m.products([x, x, y, x], true, r));
                        let (z, f) = a.mul_sub_mul_round(a, c, a, r);
                        assert_eq!((z.raw(), f), want, "{a}² - {c} * {a} {r:?}");
                    }
                }
            }
        }};
    }
    check!(Bid32, K32);
    check!(Bid64, K64);
    check!(Bid96, K96);
    check!(Bid128, K128);
    check!(Bid256, K256);
}

// Assert that these cases stay in the limb kernel. The reference
// independently selects infinity or maximum finite and flags.
#[test]
fn boundary_sums() {
    macro_rules! check {
        ($ty:ident, $layout:ident) => {{
            let m = $ty::model();
            let t = $ty::MIN_POSITIVE_SUBNORMAL;
            let n = $ty::MIN_POSITIVE;
            let top = $ty::MAX;
            let ulp: $ty = format!("1e{}", $layout::TOP - $layout::BIAS)
                .parse()
                .unwrap();
            let half: $ty = format!("5e{}", $layout::TOP - $layout::BIAS - 1)
                .parse()
                .unwrap();
            // Just below a power of ten only one digit is dropped. Here it
            // is a five with a distant tail, which is not a tie.
            let five = format!(
                "5{}1e{}",
                "0".repeat($layout::P - 2),
                -2 * $layout::P as i64
            );
            let five: $ty = five.parse().unwrap();
            for (a, b) in [
                ($ty::ONE, -five),
                (t, t),
                (n, -t),
                (n, t),
                (t, -t),
                (top, top),
                (top, ulp),
                (top, half),
                (top, -half),
            ] {
                for r in MODES {
                    for (x, y) in [(a, b), (-a, -b)] {
                        let got = sum::<$layout, _>(x.tagged(), y.tagged(), false, r).unwrap();
                        let (z, f) = $ty::native(got);
                        let want = m.expect::<$ty>(m.add(m.read(x), m.read(y), false, r));
                        assert_eq!((z.raw(), f), want, "{x} + {y} {r:?}");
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
    use super::{Layout, layouts};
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
