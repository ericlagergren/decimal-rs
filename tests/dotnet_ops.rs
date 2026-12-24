//! Operators agree with the checked methods and panic where those fail.

use std::panic::catch_unwind;

use decimal::{ConversionError, DotNetDecimal as D, dec};

#[test]
#[expect(clippy::op_ref, reason = "every ownership form is tested")]
fn operators() {
    let values = [
        D::ZERO,
        D::ONE,
        D::MAX,
        D::MIN,
        dec!(-0.05 as D),
        dec!(3 as D),
        dec!(1234.5678 as D),
        dec!(1e-28 as D),
    ];
    for a in values {
        for b in values {
            let same = |x: Result<D, ConversionError>, f: fn(D, D) -> D| {
                assert_eq!(
                    catch_unwind(|| f(a, b)).ok().map(D::to_bits),
                    x.ok().map(D::to_bits)
                );
            };
            same(a.checked_add(b), |a, b| a + b);
            same(a.checked_sub(b), |a, b| a - &b);
            same(a.checked_mul(b), |a, b| &a * b);
            same(a.checked_div(b), |a, b| &a / &b);
            same(a.checked_rem(b), |mut a, b| {
                a %= b;
                a
            });
        }
    }
    assert_eq!([D::ONE, D::TWO].iter().sum::<D>(), D::from(3));
    assert_eq!([D::TEN, D::TEN].into_iter().product::<D>(), D::ONE_HUNDRED);
    assert_eq!(dec!(-1.50 as D).abs().to_string(), "1.50");
    assert_eq!(format!("{:?}", Some(dec!(0.10 as D))), "Some(0.10)");
}

#[test]
fn machine_words() {
    assert_eq!(D::from(i64::MIN).to_string(), i64::MIN.to_string());
    assert_eq!(D::from(u64::MAX).to_string(), u64::MAX.to_string());
    assert_eq!(D::from(-7i8).to_string(), "-7");
    assert_eq!(D::try_from(u128::MAX), Err(ConversionError::Range));
}

#[test]
fn floats() {
    for (x, s) in [
        (0.1, "0.1"),
        (0.05 * 0.1, "0.005"),
        (-2.5e10, "-25000000000"),
        (0.0, "0"),
    ] {
        assert_eq!(D::from_f64_digits(x, 15).unwrap().to_string(), s);
    }
    assert_eq!(
        D::from_f64_digits(f64::NAN, 15),
        Err(ConversionError::NonFinite)
    );
    assert_eq!(D::from_f64_digits(1e30, 15), Err(ConversionError::Range));
    assert_eq!(D::from_f64_digits(1.0, 0), Err(ConversionError::Invalid));
}

#[test]
fn hash_ignores_the_scale() {
    use std::hash::{BuildHasher, RandomState};
    let state = RandomState::new();
    for zeros in 0..=28 {
        for m in [0, 1, 7, 11, 79] {
            let n = m * 10u128.pow(zeros);
            if n > D::MAX_COEFFICIENT {
                continue;
            }
            for scale in zeros..=28 {
                let x = D::new(m == 7, n, scale as u8).unwrap();
                let y = D::new(m == 7, m, (scale - zeros) as u8).unwrap();
                assert_eq!(x, y);
                assert_eq!(state.hash_one(x), state.hash_one(y), "{x}");
            }
        }
    }
}

/// An exact product keeps the sum of the scales if it can.
#[test]
fn exact_products() {
    let d = |s: &str| s.parse::<D>().unwrap();
    for (a, b, want) in [
        ("1.50", "-2.0", Ok("-3.000")),
        (
            "0.00000000000001",
            "0.00000000000010",
            Ok("0.0000000000000000000000000010"),
        ),
        (
            "0.000000000000010",
            "0.000000000000010",
            Ok("0.0000000000000000000000000001"),
        ),
        (
            "0.000000000000001",
            "0.00000000000001",
            Err(ConversionError::Inexact),
        ),
        (
            "79228162514264337593543950335",
            "1",
            Ok("79228162514264337593543950335"),
        ),
        (
            "7922816251426433759354395033.5",
            "10.0",
            Ok("79228162514264337593543950335"),
        ),
        ("0.0", "-5.00", Ok("-0.000")),
    ] {
        let z = d(a).checked_mul_exact(d(b));
        assert_eq!(
            z.map(|z| z.to_string()),
            want.map(str::to_string),
            "{a} {b}"
        );
    }
}

/// A long fraction next to the largest magnitude.
#[cfg(feature = "alloc")]
#[test]
fn from_wide_fractions() {
    use decimal::{Decimal, Rounding};
    let round =
        |s: &str, r| D::round_from(&s.parse::<Decimal>().unwrap(), r).map(|x| x.to_string());
    let max = "79228162514264337593543950335";
    let third = "3".repeat(60);
    let (down, up) = (Rounding::Down, Rounding::Up);
    assert_eq!(round(&format!("{max}.{third}"), down).as_deref(), Ok(max));
    assert_eq!(
        round(&format!("{max}.{third}"), up),
        Err(ConversionError::Range)
    );
    assert_eq!(
        round(&format!("7.{third}"), down).as_deref(),
        Ok("7.3333333333333333333333333333")
    );
    // One more digit than 28 places leave room for.
    assert_eq!(
        round(&format!("8.{third}"), up).as_deref(),
        Ok("8.333333333333333333333333334")
    );
    for s in [format!("1{}.{third}", "0".repeat(29)), "1e40".into()] {
        assert_eq!(round(&s, down), Err(ConversionError::Range), "{s}");
    }
}
