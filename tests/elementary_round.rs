//! Final rounding on bounded elementary intermediates.
use decimal::{
    ConversionError, Fixed64,
    Rounding::{Ceiling, Down, Floor, HalfEven, Up},
    Scaled128,
};

#[test]
fn directed() -> Result<(), ConversionError> {
    type D = Fixed64<2>;
    let one = D::from_raw(100);
    let two = D::from_raw(200);
    assert_eq!(one.try_exp_round(Floor)?.raw(), 271);
    assert_eq!(one.try_exp_round(Ceiling)?.raw(), 272);
    assert_eq!(two.try_ln_round(Floor)?.raw(), 69);
    assert_eq!(two.try_ln_round(Ceiling)?.raw(), 70);
    assert_eq!(
        one.try_sin_cos_round(Floor)?,
        (D::from_raw(84), D::from_raw(54))
    );
    assert_eq!(
        one.try_sin_cos_round(Ceiling)?,
        (D::from_raw(85), D::from_raw(55))
    );
    assert_eq!(two.try_acos_round(Up), Err(ConversionError::NonFinite));
    assert_eq!(D::from_raw(10000).try_tanh_round(Down)?.raw(), 99);
    assert_eq!(two.try_powi_round(-3, HalfEven)?.raw(), 12);
    assert_eq!(two.try_powi_round(-3, Up)?.raw(), 13);
    assert_eq!(two.try_pow_round(&D::from_raw(-300), Down)?.raw(), 12);
    assert_eq!(D::from_raw(800).try_log2_round(Floor)?.raw(), 300);
    assert_eq!(D::from_raw(800).try_log2_round(Ceiling)?.raw(), 300);
    Ok(())
}

#[test]
fn tiny_corrections() -> Result<(), ConversionError> {
    let x = Scaled128::new(1, 200);
    let y = Scaled128::new(-1, 200);
    let one = Scaled128::new(1, 0);
    assert!(x.try_sin_round(Down)? < x);
    assert_eq!(x.try_sin_round(Up)?, x);
    assert!(x.try_tan_round(Up)? > x);
    assert!(x.try_exp_m1_round(Up)? > x);
    assert!(y.try_ln_1p_round(Floor)? < y);
    assert!(y.try_exp_round(Floor)? < one);
    assert!(x.try_cosh_round(Ceiling)? > one);
    assert!(x.try_cos_round(Floor)? < one);
    Ok(())
}

#[test]
fn matching_defaults() -> Result<(), Box<dyn std::error::Error>> {
    macro_rules! check {
        ($($t:ty),+) => {$({
            let x="0.5".parse::<$t>()?;
            let y="2".parse::<$t>()?;
            assert_eq!(x.try_sin_cos_round(HalfEven),x.try_sin_cos());
            assert_eq!(x.try_atan2_round(&y,HalfEven),x.try_atan2(&y));
            assert_eq!(x.try_log_round(&y,HalfEven),x.try_log(&y));
            assert_eq!(x.try_exp_round(HalfEven),x.try_exp());
            assert_eq!(x.try_tanh_round(HalfEven),x.try_tanh());
            assert_eq!(x.try_pow_round(&y,HalfEven),x.try_pow(&y));
        })+};
    }
    check!(decimal::Fixed32<2>,Fixed64<2>,decimal::Fixed96<2>,decimal::Fixed128<2>,
        decimal::Fixed256<2>,decimal::Numeric<12,2>,decimal::Compact64,decimal::Scaled96,
        Scaled128,decimal::Scaled256,decimal::DotNetDecimal);
    Ok(())
}

#[test]
fn binary_powers() -> Result<(), ConversionError> {
    type T = decimal::Fixed128<2>;
    let two = T::from_raw(200);
    for k in 0..=120 {
        let x = T::from_raw((1i128 << k) * 100);
        for mode in [Floor, Ceiling] {
            assert_eq!(x.try_log2_round(mode)?.raw(), 100 * k);
            assert_eq!(x.try_log_round(&two, mode)?.raw(), 100 * k);
        }
    }
    for k in 1..=32 {
        let x = Scaled128::new(5i128.pow(k), k as i32);
        assert_eq!(x.try_log2_round(Floor)?, Scaled128::new(-i128::from(k), 0));
    }
    Ok(())
}

/// Runtime scales beyond the short table still use the extended reduction.
#[cfg(feature = "alloc")]
#[test]
fn extended_reduction() -> Result<(), ConversionError> {
    let x = Scaled128::new(7, -40_000);
    assert_eq!(x.try_sin_round(HalfEven)?, x.try_sin()?);
    assert_eq!(x.try_cos_round(HalfEven)?, x.try_cos()?);
    assert_eq!(x.try_tan_round(HalfEven)?, x.try_tan()?);
    assert_eq!(x.try_sin_cos_round(HalfEven)?, x.try_sin_cos()?);
    assert!(x.try_sin_round(Floor)? <= x.try_sin_round(Ceiling)?);
    Ok(())
}

/// One reduction for both functions leaves every result unchanged.
#[test]
fn pair_matches_components() -> Result<(), Box<dyn std::error::Error>> {
    for s in [
        "0",
        "1",
        "-0.7",
        "1.570796",
        "3.1415927",
        "-355",
        "1e-9",
        "12345.6789",
        "-0.0001",
    ] {
        macro_rules! check {
            ($($t:ty),*) => {$(
                if let Ok(x) = s.parse::<$t>() {
                    for mode in [HalfEven, Floor, Ceiling] {
                        assert_eq!(
                            x.try_sin_cos_round(mode)?,
                            (x.try_sin_round(mode)?, x.try_cos_round(mode)?),
                            "{s} {mode:?}"
                        );
                    }
                }
            )*};
        }
        check!(
            Fixed64<9>,
            decimal::Fixed128<18>,
            decimal::Fixed256<40>,
            Scaled128,
            decimal::DotNetDecimal
        );
    }
    Ok(())
}

/// A context rounds the pair like separate calls, with the same conditions.
#[cfg(feature = "alloc")]
#[test]
fn context_pair_matches_components() -> Result<(), Box<dyn std::error::Error>> {
    use decimal::{Context, Decimal};
    // Close to a zero of the cosine, the sine and neither.
    let quarter = "1.5707963267948966192313216916397514420985846996875529104874722961";
    let half = "3.14159265358979323846264338327950288419716939937510582097494459230781640628";
    for s in [
        quarter,
        half,
        "1",
        "-0.7",
        "1e-30",
        "1e-200",
        "-7e60",
        "3e1030",
        "0",
        "-0e4",
        "inf",
        "nan3",
        "123456789.987654321",
    ] {
        let x: Decimal = s.parse()?;
        for p in [1, 16, 17, 34, 35, 70, 71, 150] {
            for mode in [HalfEven, Floor, Ceiling] {
                for bounds in [None, Some((-20, 20))] {
                    let mut c = Context::new(p)?.with_rounding(mode);
                    if let Some((low, high)) = bounds {
                        c = c.with_exponents(low, high)?;
                    }
                    let mut separate = c;
                    let (sin, cos) = c.sin_cos(&x);
                    let want = (separate.sin(&x), separate.cos(&x));
                    assert_eq!(
                        (sin.to_string(), cos.to_string(), c.status()),
                        (want.0.to_string(), want.1.to_string(), separate.status()),
                        "{s} {p} {mode:?}"
                    );
                }
            }
        }
    }
    Ok(())
}
