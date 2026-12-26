//! Compare reusable operations against the returning API, including status.
#![allow(clippy::unwrap_used, reason = "test literals and valid contexts")]

use core::cmp::Ordering;

use numkit::{Context, Decimal, DecimalBuffer, DecimalDestination, Rounding};

fn check(out: &mut impl DecimalDestination, ctx: Context, x: &Decimal, y: &Decimal, z: &Decimal) {
    macro_rules! compare {
        ($method:ident, $into:ident, $($arg:expr),+) => {{
            let mut a = ctx;
            let mut b = ctx;
            let expected = a.$method($($arg),+);
            let result = b.$into(out, $($arg),+);
            assert_eq!(
                expected.total_cmp(result),
                Ordering::Equal,
                "{} {ctx:?} {x} {y} {z} returned {result} vs {expected}",
                stringify!($method),
            );
            assert_eq!(
                a.status(),
                b.status(),
                "{} {ctx:?} {x} {y} {z}",
                stringify!($method),
            );
        }}
    }
    compare!(add, add_into, x, y);
    compare!(sub, sub_into, x, y);
    compare!(mul, mul_into, x, y);
    compare!(div, div_into, x, y);
    compare!(rem, rem_into, x, y);
    compare!(round, round_into, x);
    compare!(fma, fma_into, x, y, z);
}

#[test]
fn reuse_with_changing_widths_and_rounding() {
    let mut dst = Decimal::ZERO;
    let mut buf = DecimalBuffer::default();
    let mut state = 526758u64;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        state
    };
    let mut operand = |width: usize, e: i32| {
        let mut s = String::from(if next() % 2 == 0 { "8" } else { "-6" });
        for _ in 1..width {
            s.push(char::from(b'0' + (next() % 10) as u8));
        }
        format!("{s}E{e}").parse::<Decimal>().unwrap()
    };
    for mode in [
        Rounding::HalfEven,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
        Rounding::Ceiling,
        Rounding::Floor,
        Rounding::ZeroFiveUp,
        Rounding::Down,
        Rounding::Up,
    ] {
        for p in [1, 16, 34, 38, 39, 40, 57, 100, 317] {
            for gap in [-22, -19, -5, -1, 0, 1, 5, 19, 20, 65] {
                let mut ctx = Context::new(p).unwrap().with_rounding(mode);
                if gap % 2 == 0 {
                    ctx = ctx.with_exponents(-80, 80).unwrap().with_clamp(true);
                }
                for (m, n) in [(p, p), (34, 39), (100, 1), (19, 95), (115, 76), (2, 3)] {
                    let x = operand(m, gap);
                    let y = operand(n, 0);
                    let z = operand(n, -3);
                    check(&mut dst, ctx, &x, &y, &z);
                    check(&mut buf, ctx, &x, &y, &z);
                }
            }
        }
    }
}

#[test]
fn exact_specials_cancellation_and_tiny_results() {
    let mut buf = DecimalBuffer::default();
    let big = "9".repeat(96);
    let values = [
        "-0.00",
        "0",
        "1",
        "-2",
        "3",
        "1E-920",
        "sNaN12",
        "NaN",
        "Infinity",
        "-Infinity",
        &big,
        &format!("-{big}"),
        &format!("{big}E-120"),
    ]
    .map(|s| s.parse::<Decimal>().unwrap());
    for ctx in [
        Context::UNLIMITED,
        Context::new(40)
            .unwrap()
            .with_exponents(-10, 10)
            .unwrap()
            .with_rounding(Rounding::Floor),
        Context::DEFAULT,
    ] {
        for x in &values {
            for y in &values {
                check(&mut buf, ctx, x, y, &-x);
            }
        }
    }
    let mut ctx = Context::new(100).unwrap();
    let x = big.parse::<Decimal>().unwrap();
    ctx.add_into(&mut buf, &x, &Decimal::ONE);
    assert_eq!(buf.value(), &ctx.add(&x, &Decimal::ONE));
    assert_eq!(buf.into_inner(), ctx.add(&x, &Decimal::ONE));
}

#[test]
fn transform_products_with_reused_destinations() {
    let mut out = DecimalBuffer::default();
    let mut plain = Decimal::ZERO;
    for n in [512, 1024, 1025, 1281, 1280, 513, 37] {
        let x =
            Decimal::from_decimal_limbs(false, &vec![9_999_999_999_999_999_999; n], -7).unwrap();
        let y = Decimal::from_decimal_limbs(true, &vec![7_654_321_098_765_432_109; n], 4).unwrap();
        let mut exact = Context::UNLIMITED;
        let expected = exact.mul(&x, &y);
        assert_eq!(expected.coefficient(), x.coefficient() * y.coefficient());
        let cancel = -&expected;
        for mode in [
            Rounding::HalfEven,
            Rounding::HalfUp,
            Rounding::HalfDown,
            Rounding::HalfCeiling,
            Rounding::HalfFloor,
            Rounding::Ceiling,
            Rounding::Floor,
            Rounding::ZeroFiveUp,
            Rounding::Down,
            Rounding::Up,
        ] {
            let mut control = Context::new(43).unwrap().with_rounding(mode);
            let mut buffered = control;
            let mut ordinary = control;
            let product = control.mul(&x, &y);
            assert_eq!(
                buffered.mul_into(&mut out, &x, &y).total_cmp(&product),
                Ordering::Equal
            );
            assert_eq!(
                ordinary.mul_into(&mut plain, &x, &y).total_cmp(&product),
                Ordering::Equal
            );
            assert_eq!(buffered.status(), control.status());
            assert_eq!(ordinary.status(), control.status());
            let mut control = Context::UNLIMITED.with_rounding(mode);
            let mut buffered = control;
            let zero = control.fma(&x, &y, &cancel);
            assert!(zero.is_zero());
            assert_eq!(
                buffered
                    .fma_into(&mut out, &x, &y, &cancel)
                    .total_cmp(&zero),
                Ordering::Equal
            );
            assert_eq!(buffered.status(), control.status());
        }
    }
}
