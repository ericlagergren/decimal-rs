//! Exercise all four signed limbs and the exact-to-rounded transition.
use decimal::{ConversionError, Fixed256, Rounding, Scaled256 as D};
#[test]
fn alignment_and_cancellation() -> Result<(), ConversionError> {
    let six = D::from_i128(6, 0);
    let five = D::parse_quantum(&format!("5.{}", "0".repeat(76)))?;
    let one = six.checked_sub(five)?;
    assert_eq!(one.scale(), 76);
    assert_eq!(one, D::from_i128(1, 0));
    assert!(six > five);
    assert!(six.checked_neg()? < five.checked_neg()?);
    let almost = D::from_i128(1, 76);
    let z = D::from_i128(1, 0).checked_sub(almost)?;
    assert_eq!(z.to_string(), format!("0.{}", "9".repeat(76)));
    assert!(six.checked_sub(D::from_i128(1, 77)).is_err());
    let z = D::from_i128(0, i32::MIN);
    let t = D::from_i128(-1, i32::MAX);
    assert!(t < z);
    assert_eq!(z.checked_add(t)?.scale(), i32::MAX);
    assert!(D::MIN < t);
    Ok(())
}

#[test]
fn signed_product_and_retry() -> Result<(), ConversionError> {
    const M: D = D::new(Fixed256::<0>::MIN.raw(), 2);
    const P: Result<D, ConversionError> = M.checked_mul(D::from_i128(1, 3), Rounding::HalfEven);
    assert_eq!((P?.raw(), P?.scale()), (M.raw(), 5));
    let max = D::new(Fixed256::<0>::MAX.raw(), 0);
    let z = max.checked_mul_exact(D::from_i128(10, 1))?;
    assert_eq!((z.raw(), z.scale()), (max.raw(), 0));
    let b = D::from_i128(1, 1);
    let t = D::from_i128(5, i32::MAX);
    assert_eq!(t.const_mul(b, Rounding::HalfEven)?.raw(), D::ZERO.raw());
    assert_eq!(
        t.checked_mul(b, Rounding::HalfUp)?,
        D::from_i128(1, i32::MAX)
    );
    for r in [
        Rounding::Up,
        Rounding::Down,
        Rounding::HalfEven,
        Rounding::HalfDown,
        Rounding::HalfUp,
        Rounding::Floor,
        Rounding::Ceiling,
        Rounding::ZeroFiveUp,
    ] {
        for x in [M, max, D::new([11, 22, 33, 44], 2)] {
            let z = x.checked_mul(max, r)?;
            let w = x.const_mul_add(max, D::from_i128(0, x.scale()), r)?;
            assert_eq!((z.raw(), z.scale()), (w.raw(), w.scale()));
        }
    }
    Ok(())
}

#[test]
fn const_batch_product() {
    const OUTPUT: [D; 1] = {
        let mut out = [D::ZERO];
        let a = [D::from_i128(15, 1)];
        assert!(D::batch_mul(&a, &a, &mut out, Rounding::HalfEven).is_ok());
        out
    };
    assert_eq!(OUTPUT, [D::from_i128(225, 2)]);
}
