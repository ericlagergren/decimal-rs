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
