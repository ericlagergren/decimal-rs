//! Assignment must preserve the borrowed operators' precision and quantum.
#![allow(clippy::unwrap_used, reason = "generated inputs are decimal literals")]

use core::cmp::Ordering;

use decimal::Decimal;

fn compare(x: &Decimal, y: &Decimal) {
    macro_rules! check {
        ($assign:tt, $op:tt) => {{
            let expected = x $op y;
            let mut z = x.clone();
            z $assign y;
            assert_eq!(z.total_cmp(&expected), Ordering::Equal, "{} {} {} = {} vs {}", x, stringify!($op), y, z, expected);
            let mut z = x.clone();
            z $assign y.clone();
            assert_eq!(z.total_cmp(&expected), Ordering::Equal);
        }};
    }
    check!(+=, +);
    check!(-=, -);
    check!(*=, *);
    check!(/=, /);
    check!(%=, %);
}

#[test]
fn signs_scales_and_special_values() {
    for x in [
        "5",
        "-0.00",
        "Infinity",
        "-sNaN23",
        "NaN17",
        &"7".repeat(76),
        &format!("-{}E-3", "9".repeat(95)),
    ] {
        let a: Decimal = x.parse().unwrap();
        for y in [
            "0",
            "-0.0",
            "1",
            "-1",
            "2",
            "3",
            "10",
            "1E+40",
            "1E-513",
            "NaN2",
            "-Infinity",
            "sNaN1",
            &"7".repeat(76),
            &"9".repeat(95),
        ] {
            compare(&a, &y.parse().unwrap());
        }
    }
}

#[test]
fn word_boundaries_and_reversed_borrows() {
    let mut state = 14363u64;
    let mut operand = |width: usize, gap: i32| {
        let mut s = String::from(if state & 1 == 0 { "7" } else { "-4" });
        for _ in 1..width {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            s.push(char::from(b'0' + (state % 10) as u8));
        }
        format!("{s}E{gap}").parse::<Decimal>().unwrap()
    };
    for n in [39, 40, 56, 57, 58, 100, 190, 800] {
        for m in [1, 17, 19, 20, 34, 38, 39, 57, 123, n, n + 1] {
            for gap in [-38, -20, -19, -18, -1, 0, 1, 5, 18, 19, 20, 38] {
                compare(&operand(n, gap), &operand(m, 0));
            }
        }
    }
}

#[test]
fn remainder_assignment_observes_exponent_limits() {
    use decimal::{BigUint, MAX_EXPONENT, MAX_PRECISION};

    for exp in [MAX_EXPONENT, -MAX_EXPONENT - MAX_PRECISION as i64] {
        let x = Decimal::from_parts(false, BigUint::from(10u8).pow(39), exp).unwrap();
        let y = Decimal::from_parts(false, BigUint::from(10u8).pow(40), exp).unwrap();
        let expected = &x % &y;
        let mut result = x;
        result %= &y;
        assert_eq!(result.total_cmp(&expected), Ordering::Equal, "{exp}");
    }
}

#[test]
fn inline_product_carries_and_promotion() {
    const BASE: u128 = 10_000_000_000_000_000_000;
    let values = [
        0,
        1,
        2,
        BASE - 1,
        BASE,
        BASE + 1,
        u128::MAX / BASE,
        u128::MAX / BASE + 1,
        10u128.pow(34) - 1,
        BASE * BASE - 1,
        BASE * BASE,
        u128::MAX,
    ];
    for a in values {
        for b in values {
            let x = -Decimal::from(a);
            let y = Decimal::from(b);
            let expected = &x * &y;
            let mut z = x;
            z *= &y;
            assert_eq!(z.total_cmp(&expected), Ordering::Equal, "{a} * {b}");
            assert_eq!(z.mantissa(), a.checked_mul(b));
        }
    }
}

#[test]
fn inline_product_exponent_limits() {
    use decimal::{BigUint, MAX_EXPONENT};

    for exp in [
        MAX_EXPONENT - 75,
        MAX_EXPONENT - 74,
        MAX_EXPONENT,
        -MAX_EXPONENT,
    ] {
        let mut x = Decimal::from_parts(true, BigUint::from(10u8).pow(37), exp).unwrap();
        let y = Decimal::new(10i128.pow(38) - 1, 0);
        let expected = &x * &y;
        x *= y;
        assert_eq!(x.total_cmp(&expected), Ordering::Equal, "{exp}");
    }
}

#[test]
fn inline_quotient_guards_and_exact_zeros() {
    // Equal widths give 16 significant digits on either side of one.
    // Exercise ties of both parities, sticky tails and a rounding carry.
    let d = 10u128.pow(33);
    for a in [
        d,
        5 * d,
        d / 2,
        d + 5 * 10u128.pow(17) - 1,
        d + 5 * 10u128.pow(17),
        d + 5 * 10u128.pow(17) + 1,
        d + 15 * 10u128.pow(17),
        10 * d - 1,
        d - 1,
    ] {
        for b in [d, 3 * d, d - 1] {
            compare(&Decimal::new(-(a as i128), 4), &Decimal::new(b as i128, 2));
        }
    }
}

#[test]
fn inline_quotient_normalization_and_scale_limits() {
    use decimal::{BigUint, MAX_EXPONENT};
    for d in [
        u64::MAX as u128,
        1 << 64,
        (1 << 64) + 1,
        10u128.pow(33),
        (1 << 127) - 1,
        1 << 127,
        u128::MAX,
    ] {
        let y = Decimal::from(d);
        for n in [1, 16, 17, 18, 19, 20, 30, 31, 32, 33, 34, 37, 38] {
            let a = BigUint::from(10u8).pow(n) - 1u8;
            for exp in [0, MAX_EXPONENT, -MAX_EXPONENT, -MAX_EXPONENT - 16] {
                let mut x = Decimal::from_parts(true, a.clone(), exp).unwrap();
                let expected = &x / &y;
                x /= &y;
                assert_eq!(x.total_cmp(&expected), Ordering::Equal, "{a}E{exp} / {d}");
            }
        }
    }
}
