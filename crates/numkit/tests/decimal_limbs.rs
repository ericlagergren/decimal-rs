//! Context arithmetic compared with exact integers rounded here.

#![allow(clippy::unwrap_used, reason = "literals in this file are valid")]

use std::cmp::Ordering;

use numkit::{BigUint, Context, Decimal, Rounding, Status};

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Up,
    Rounding::Down,
    Rounding::Floor,
    Rounding::Ceiling,
    Rounding::ZeroFiveUp,
];

/// A sign, a magnitude and an exponent.
type Exact = (bool, BigUint, i64);

fn ten(n: i64) -> BigUint {
    BigUint::from(10u8).pow(n.try_into().unwrap())
}

/// Round the quotient n / d × 10^e to p digits, from the definitions of the
/// modes.
fn rounded((neg, n, e): Exact, d: &BigUint, p: usize, mode: Rounding) -> (Decimal, Status) {
    let digits = |q: &BigUint| q.to_string().len();
    let (mut n, mut e, mut d) = (n, e, d.clone());
    if &n % &d != BigUint::ZERO {
        // Append zeros until the quotient has a digit to spare. An exact
        // quotient keeps none of them.
        let places = (p + 2 + digits(&d)).saturating_sub(digits(&n));
        n *= ten(places as i64);
        e -= places as i64;
        if &n % &d == BigUint::ZERO {
            n /= &d;
            d = BigUint::from(1u8);
            for _ in 0..places {
                if &n % 10u8 != BigUint::ZERO {
                    break;
                }
                n /= 10u8;
                e += 1;
            }
        }
    }
    let cut = digits(&(&n / &d)).saturating_sub(p) as i64;
    d *= ten(cut);
    e += cut;
    let (mut q, r) = (&n / &d, &n % &d);
    if r == BigUint::ZERO {
        let status = if cut > 0 {
            Status::ROUNDED
        } else {
            Status::EMPTY
        };
        return (Decimal::from_parts(neg, q, e).unwrap(), status);
    }
    let half = (&r * 2u8).cmp(&d);
    let odd = &q % 2u8 == BigUint::from(1u8);
    let up = match mode {
        Rounding::HalfEven => half == Ordering::Greater || (half == Ordering::Equal && odd),
        Rounding::HalfUp => half != Ordering::Less,
        Rounding::HalfDown => half == Ordering::Greater,
        Rounding::HalfCeiling => half == Ordering::Greater || (half == Ordering::Equal && !neg),
        Rounding::HalfFloor => half == Ordering::Greater || (half == Ordering::Equal && neg),
        Rounding::Up => true,
        Rounding::Down => false,
        Rounding::Floor => neg,
        Rounding::Ceiling => !neg,
        Rounding::ZeroFiveUp => &q % 5u8 == BigUint::ZERO,
    };
    if up {
        q += 1u8;
        if digits(&q) > p {
            q /= 10u8;
            e += 1;
        }
    }
    let z = Decimal::from_parts(neg, q, e).unwrap();
    (z, Status::ROUNDED | Status::INEXACT)
}

/// Exact sum with the preferred exponent.
fn sum(x: &Exact, y: &Exact, mode: Rounding) -> Exact {
    let e = x.2.min(y.2);
    let (a, b) = (&x.1 * ten(x.2 - e), &y.1 * ten(y.2 - e));
    if x.0 == y.0 {
        return (x.0, a + b, e);
    }
    match a.cmp(&b) {
        Ordering::Less => (y.0, b - a, e),
        Ordering::Equal => (mode == Rounding::Floor, BigUint::ZERO, e),
        Ordering::Greater => (x.0, a - b, e),
    }
}

fn product(x: &Exact, y: &Exact) -> Exact {
    (x.0 != y.0, &x.1 * &y.1, x.2 + y.2)
}

/// Square root with at least p + 2 digits. A final digit of one stands for
/// the rest of an irrational root, and an exact root has the preferred exponent.
fn root(x: &Exact, p: usize) -> Exact {
    let places = 2 * (p as i64 + 2) + x.2.rem_euclid(2);
    let (n, e) = (&x.1 * ten(places), (x.2 - places) / 2);
    let mut q = n.sqrt();
    if &q * &q != n {
        return (false, q * 10u8 + 1u8, e - 1);
    }
    let zeros = (e..x.2.div_euclid(2))
        .take_while(|_| {
            let exact = &q % 10u8 == BigUint::ZERO;
            if exact {
                q /= 10u8;
            }
            exact
        })
        .count();
    (false, q, e + zeros as i64)
}

/// Coefficients around the limits of one, two and four limbs, decades,
/// ties and long runs of equal digits.
fn coefficients(next: &mut impl FnMut(u64) -> u64) -> BigUint {
    let len = match next(6) {
        0 => 38 + next(3),
        1 => 69 + next(2),
        2 => 1 + next(20),
        _ => 1 + next(70),
    };
    let mut digits: Vec<u8> = (0..len).map(|_| b'0' + next(10) as u8).collect();
    for _ in 0..next(3) {
        let from = next(len) as usize;
        let to = (from + 1 + next(len) as usize).min(len as usize);
        let fill = b"095"[next(3) as usize];
        digits.get_mut(from..to).unwrap().fill(fill);
    }
    let n = String::from_utf8(digits).unwrap().parse().unwrap();
    if n == BigUint::ZERO {
        BigUint::from(1u8)
    } else {
        n
    }
}

#[test]
fn rounds_exact_intermediates_once() {
    let mut state = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = |n: u64| {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        (state >> 8) % n
    };
    let one = BigUint::from(1u8);
    let rounds = if cfg!(debug_assertions) {
        4_000
    } else {
        100_000
    };
    for i in 0..rounds {
        let spread = [1, 12, 90, 200][next(4) as usize];
        let mut x: [Exact; 3] = core::array::from_fn(|_| {
            let n = coefficients(&mut next);
            (next(2) == 0, n, next(2 * spread) as i64 - spread as i64)
        });
        if i % 8 == 0 {
            // Cancel all or most digits.
            x[1] = (!x[0].0, &x[0].1 + next(2), x[0].2);
        }
        let p = if next(3) == 0 { 70 } else { 1 + next(70) } as usize;
        let mode = MODES[next(8) as usize];
        let [a, b, c] = &x;
        let [u, v, w] = &x
            .clone()
            .map(|(s, n, e)| Decimal::from_parts(s, n, e).unwrap());
        let mut cx = Context::new(p).unwrap().with_rounding(mode);
        let check = |name: &str, z: Decimal, status: Status, exact: Exact, d: &BigUint| {
            let (want, flags) = rounded(exact, d, p, mode);
            let same = z.same_quantum(&want) && z.total_cmp(&want) == Ordering::Equal;
            assert!(same, "{name} {u} {v} {w} p={p} {mode:?}: {z}, not {want}");
            assert_eq!(status, flags, "{name} {u} {v} {w} p={p} {mode:?}");
        };
        let z = cx.add(u, v);
        check("add", z, cx.clear_status(), sum(a, b, mode), &one);
        let z = cx.mul(u, v);
        check("mul", z, cx.clear_status(), product(a, b), &one);
        let z = cx.div(u, v);
        let quotient = (a.0 != b.0, a.1.clone(), a.2 - b.2);
        check("div", z, cx.clear_status(), quotient, &b.1);
        let z = cx.sqrt_round(&u.abs(), mode);
        check("sqrt", z, cx.clear_status(), root(a, p), &one);
        // Most squares are exact, unless the root is longer than p.
        let square = (false, &b.1 * &b.1, 2 * b.2 + next(2) as i64);
        let y = Decimal::from_parts(false, square.1.clone(), square.2).unwrap();
        let z = cx.sqrt_round(&y, mode);
        check(
            "sqrt of a square",
            z,
            cx.clear_status(),
            root(&square, p),
            &one,
        );
        let z = cx.fma(u, v, w);
        let exact = sum(&product(a, b), c, mode);
        check("fma", z, cx.clear_status(), exact, &one);
        let z = cx.mul_add_mul(u, v, v, w);
        let exact = sum(&product(a, b), &product(b, c), mode);
        check("ab+cd", z, cx.clear_status(), exact, &one);
    }
}

#[test]
fn distant_operands_break_ties() {
    // A tie at 40 digits, moved by an operand far below the last one.
    let tie = format!("2{}5", "0".repeat(39)).parse::<Decimal>().unwrap();
    let even: Decimal = format!("2{}E1", "0".repeat(39)).parse().unwrap();
    let odd: Decimal = format!("2{}1E1", "0".repeat(38)).parse().unwrap();
    let mut cx = Context::new(40).unwrap();
    for exponent in [-30, -31, -45, -80, -900_000] {
        let tail: Decimal = format!("1E{exponent}").parse().unwrap();
        assert_eq!(cx.add(&tie, &tail), odd, "{exponent}");
        assert_eq!(cx.sub(&tie, &tail), even, "{exponent}");
    }
    assert_eq!(cx.add(&tie, &Decimal::ZERO), even);
}

#[test]
fn exponent_limits_use_the_general_path() {
    let nines = "9".repeat(70);
    let d = |s: &str| s.parse::<Decimal>().unwrap();
    let mut cx = Context::new(70).unwrap().with_exponents(-100, 100).unwrap();
    let x: Decimal = format!("{nines}E31").parse().unwrap();
    // The carry leaves the range.
    assert!(cx.add(&x, &d("5E30")).is_infinite());
    assert!(cx.clear_status().contains(Status::OVERFLOW));
    let even = d(&format!("{}8E31", "9".repeat(69)));
    assert_eq!(cx.sub(&x, &d("5E30")), even);
    // One step below the normal range, 69 digits round up into it.
    let z = cx.mul(&d(&format!("{nines}E-170")), &Decimal::ONE);
    let normal = d(&format!("1{}E-169", "0".repeat(69)));
    assert!(z == normal && z.same_quantum(&normal), "{z}");
    assert!(
        cx.clear_status()
            .contains(Status::SUBNORMAL | Status::UNDERFLOW)
    );
    // Two steps below, all 68 remaining digits carry.
    let z = cx.mul(&d(&format!("{nines}E-170")), &d("0.1"));
    let least = d(&format!("1{}E-169", "0".repeat(68)));
    assert!(z == least && z.same_quantum(&least), "{z}");
    assert!(cx.status().contains(Status::SUBNORMAL | Status::UNDERFLOW));
    // Clamping pads a short coefficient until its exponent fits.
    let mut cx = cx.with_clamp(true);
    cx.clear_status();
    let x = d(&format!("1{}1E17", "0".repeat(20)));
    let z = cx.mul(&x, &x);
    assert_eq!((z.exponent(), z.precision()), (31, 46));
    assert_eq!(z, Context::UNLIMITED.clone().mul(&x, &x));
    assert_eq!(cx.status(), Status::CLAMPED);
}

/// Cross a decimal word boundary in both directions, including an exact
/// shift, ties, a borrow through zeros and a carry through nines.
#[test]
fn shifted_addition_rounds_once() {
    let one = BigUint::from(1u8);
    for p in [16, 34, 39, 57, 76, 100, 257] {
        let power = ten(p);
        let leading = &power / 10u8;
        for gap in 1..=19.min(p - 1) {
            let unit = ten(gap);
            let half = &unit / 2u8;
            for (a, b) in [
                (&power - 1u8, &leading + &half),
                (&leading * 3u8, &leading + &half - 1u8),
                (&leading * 5u8, &leading + &half + 1u8),
                (&leading * 8u8, leading.clone()),
                (leading.clone(), &power - 1u8),
                (&power - &leading / &unit - 1u8, &leading + &half),
            ] {
                let x = Decimal::from_parts(false, a.clone(), 0).unwrap();
                let y = Decimal::from_parts(false, b.clone(), -gap).unwrap();
                for mode in MODES {
                    let mut cx = Context::new(p as usize).unwrap().with_rounding(mode);
                    for neg in [false, true] {
                        let z = if neg { cx.sub(&y, &x) } else { cx.add(&y, &x) };
                        let exact = sum(&(neg, a.clone(), 0), &(false, b.clone(), -gap), mode);
                        let (want, flags) = rounded(exact, &one, p as usize, mode);
                        assert_eq!(z.total_cmp(&want), Ordering::Equal, "{x} {y} {mode:?}");
                        assert_eq!(cx.clear_status(), flags, "{x} {y} {mode:?}");
                    }
                }
            }
        }
    }
}

#[test]
fn shifted_rounding_promotes_inline_coefficient() {
    let mut cx = Context::new(39).unwrap();
    let x = Decimal::from(u128::MAX);
    let y = Decimal::new(5, 1);
    let z = cx.add(&x, &y);
    assert_eq!(z.coefficient(), BigUint::from(u128::MAX) + 1u8);
    assert_eq!(z.exponent(), 0);
    assert_eq!(cx.status(), Status::ROUNDED | Status::INEXACT);
}

/// Alignment can require three words even when either input or the
/// rounded result fits inline. Check the full quantum and flags.
#[test]
fn three_word_alignment() {
    let one = BigUint::from(1u8);
    let max = BigUint::from(u128::MAX);
    let a = ten(33) * 5u8;
    for (gap, left, right) in [
        (5, a.clone(), ten(33) + 7u8),
        (5, a.clone(), ten(38) * 4u8 + 49_999u32),
        (5, a.clone(), ten(38) * 4u8 + 50_000u32),
        (5, a.clone(), ten(38) * 4u8 + 50_001u32),
        (5, a.clone(), ten(38) * 5u8),
        (5, a.clone(), ten(38) * 5u8 + 1u8),
        (5, a, ten(38) * 5u8 - 1u8),
        (1, &max / 10u8, &max % 10u8),
        (1, &max / 10u8, &max % 10u8 + 1u8),
        (19, ten(38) - 1u8, ten(19) - 1u8),
        (19, ten(38) - 1u8, ten(19)),
    ] {
        let x = Decimal::from_parts(false, left.clone(), 0).unwrap();
        let y = Decimal::from_parts(false, right.clone(), -gap).unwrap();
        for mode in MODES {
            for p in [34, 37, 38, 40, 57] {
                let mut cx = Context::new(p).unwrap().with_rounding(mode);
                for (sx, sy) in [(false, false), (false, true), (true, false)] {
                    let exact = sum(&(sx, left.clone(), 0), &(sy, right.clone(), -gap), mode);
                    let (want, flags) = rounded(exact, &one, p, mode);
                    let z = if sx {
                        cx.sub(&y, &x)
                    } else if sy {
                        cx.sub(&x, &y)
                    } else {
                        cx.add(&x, &y)
                    };
                    assert_eq!(z.total_cmp(&want), Ordering::Equal, "{x} {y} {mode:?} {p}");
                    assert_eq!(cx.clear_status(), flags, "{x} {y} {mode:?} {p}");
                }
            }
        }
    }
}
