//! Exercise all four signed limbs and the exact-to-rounded transition.
use numkit::{ConversionError, Fixed256, Rounding, Scaled256 as D};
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
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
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

#[test]
fn signed_half_boundary() {
    for value in [i128::MIN, -1, 0, 1, i128::MAX] {
        let small = D::from_i128(value, 0);
        let [a, b, _, _] = small.raw();
        // Keep the same low half, but change either upper word.
        let positive = D::new([a, b, 1, 0], 1);
        let negative = D::new([a, b, u64::MAX - 1, u64::MAX], 1);
        let fine = D::from_i128(value, 2);
        assert!(negative < fine && fine < positive);
        assert!(D::new([a, b, 0, 1], 1) > fine);
        assert!(D::new([a, b, u64::MAX, u64::MAX - 1], 1) < fine);
        assert_eq!(small.cmp(&fine), value.cmp(&0));
    }
}

#[test]
fn leading_nibble() {
    let max = D::new(Fixed256::<0>::MAX.raw(), 1);
    let min = D::new(Fixed256::<0>::MIN.raw(), 1);
    let positive = D::new([0, 0, 0, 1 << 60], 0);
    let negative = D::new([!0, !0, !0, !(1 << 60)], 0);
    assert!(positive > max && max < positive);
    assert!(negative < min && min > negative);
    let small = D::new([0, 0, 0, 1 << 59], 0);
    assert!(small < max);
    assert!(small.checked_neg().is_ok_and(|x| x > min));
}

#[test]
fn equal_scale_order() {
    let values = [
        D::new(Fixed256::<0>::MIN.raw(), 2),
        D::from_i128(i128::MIN, 2),
        D::from_i128(-1, 2),
        D::from_i128(0, 2),
        D::from_i128(i128::MAX, 2),
        D::new([0, 1 << 63, 0, 0], 2),
        D::new(Fixed256::<0>::MAX.raw(), 2),
    ];
    for (i, a) in values.iter().enumerate() {
        for (j, b) in values.iter().enumerate() {
            assert_eq!(a.cmp(b), i.cmp(&j));
        }
    }
}
