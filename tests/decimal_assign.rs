//! Assignment must preserve the borrowed operators' precision and quantum.
#![cfg(feature = "alloc")]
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
