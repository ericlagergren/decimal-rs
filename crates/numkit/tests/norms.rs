//! Norms remain finite when individual squares overflow or underflow.
use core::{fmt::Debug, str::FromStr};

use numkit::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalMath, DotNetDecimal,
    Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256,
    InterchangeContext, Numeric, Rounding, Scaled96, Scaled128, Scaled256, Status,
};
type Result = core::result::Result<(), Box<dyn std::error::Error>>;
type Checked<T> = core::result::Result<T, ConversionError>;

fn common<T: DecimalMath + Debug + FromStr<Err: std::error::Error + 'static>>() -> Result {
    let xs = ["-3".parse::<T>()?, "4".parse()?];
    assert_eq!(T::try_norm_l1_exact(&xs)?, "7".parse()?);
    assert_eq!(T::try_norm_l2_exact(&xs)?, "5".parse()?);
    assert_eq!(T::try_norm_inf_exact(&xs)?, "4".parse()?);
    assert_eq!(T::try_sum_squares_exact(&xs)?, "25".parse()?);
    assert_eq!(T::try_mean_square_exact(&xs)?, "12.5".parse()?);
    assert_eq!(T::try_rms_exact(&xs), Err(ConversionError::Inexact));
    assert_eq!(
        T::try_rms_exact(&["-3".parse()?, "3".parse()?])?,
        "3".parse()?
    );
    assert!(T::try_norm_l2(&[])?.is_zero());
    assert_eq!(T::try_rms(&[]), Err(ConversionError::Invalid));
    assert_eq!(T::try_mean_square(&[]), Err(ConversionError::Invalid));
    assert!(
        T::try_rms_round(&xs, Rounding::HalfEven)?
            .1
            .contains(Status::INEXACT | Status::ROUNDED)
    );
    Ok(())
}
#[test]
fn parity() -> Result {
    macro_rules! check {
        ($($t:ty),+) => { $({
            const X:$t=<$t>::MAX;
            const Z:$t=<$t>::ZERO;
            const A:Checked<$t>=<$t>::norm_l1(&[X]);
            const B:Checked<$t>=<$t>::norm_l2_exact(&[X,Z]);
            const C:Checked<$t>=<$t>::norm_inf(&[Z,X]);
            const D:Checked<$t>=<$t>::rms_exact(&[X,X,X]);
            const E:Checked<$t>=<$t>::sum_squares(&[Z]);
            const F:Checked<($t,Status)>=<$t>::mean_square_round(&[Z],Rounding::Up);
            assert_eq!((A?,B?,C?,D?),(X,X,X,X));
            assert_eq!((E?,F?.0),(Z,Z));
            common::<$t>()?;
        })+ };
    }
    check!(Bid32,Bid64,Bid96,Bid128,Bid256,Dpd32,Dpd64,Dpd96,Dpd128,Dpd256,Fixed32<2>,Fixed64<2>,Fixed96<2>,Fixed128<2>,Fixed256<2>,Numeric<5,2>,Compact64,Scaled96,Scaled128,Scaled256,DotNetDecimal);
    #[cfg(feature = "alloc")]
    common::<numkit::Decimal>()?;
    Ok(())
}
#[test]
fn limits_and_gaps() -> Result {
    type F = Fixed256<0>;
    assert_eq!(F::norm_inf(&[F::MIN]), Err(ConversionError::Range));
    assert_eq!(F::norm_l1(&[F::MIN]), Err(ConversionError::Range));
    assert_eq!(F::norm_l2(&[F::MAX, F::MAX]), Err(ConversionError::Range));
    assert_eq!(F::rms_exact(&[F::MAX; 16])?, F::MAX);
    let t = Dpd128::MIN_POSITIVE_SUBNORMAL;
    assert_eq!(Dpd128::norm_l2_exact(&[t])?, t);
    assert_eq!(Dpd128::rms_exact(&[t, t])?, t);
    assert_eq!(
        Dpd128::norm_l1(&[Dpd128::NAN]),
        Err(ConversionError::NonFinite)
    );
    assert_eq!(
        Bid64::norm_l2(&[Bid64::INFINITY]),
        Err(ConversionError::NonFinite)
    );
    let mut cx = InterchangeContext::new(Rounding::Ceiling);
    assert_eq!(cx.norm_l2(&[t, Dpd128::ONE])?, Dpd128::ONE.next_up());
    assert!(cx.status().contains(Status::INEXACT));
    let xs = [
        Scaled256::new(F::MAX.raw(), i32::MIN),
        Scaled256::from_i128(1, i32::MAX),
    ];
    assert_eq!(Scaled256::norm_l2_exact(&xs), Err(ConversionError::Inexact));
    assert_eq!(Scaled256::norm_l2(&xs)?, Scaled256::MAX);
    assert_eq!(
        Scaled256::norm_l2_round(&xs, Rounding::Ceiling),
        Err(ConversionError::Range)
    );
    let y = Bid32::MAX;
    let (z, s) = Bid32::norm_l2_round(&[y, y], Rounding::HalfEven)?;
    assert!(z.is_infinite() && s.contains(Status::OVERFLOW));
    Ok(())
}
#[test]
fn tie_modes() -> Result {
    type F = Fixed32<0>;
    let xs = [F::from_raw(-1), F::ZERO, F::ZERO, F::ZERO];
    for (mode, expected) in [
        (Rounding::HalfEven, 0),
        (Rounding::HalfUp, 1),
        (Rounding::HalfDown, 0),
        (Rounding::HalfCeiling, 1),
        (Rounding::HalfFloor, 0),
        (Rounding::ZeroFiveUp, 1),
        (Rounding::Floor, 0),
        (Rounding::Ceiling, 1),
        (Rounding::Up, 1),
        (Rounding::Down, 0),
    ] {
        assert_eq!(F::rms_round(&xs, mode)?.0.raw(), expected);
    }
    type Tens = Fixed32<-1>;
    assert_eq!(
        Tens::norm_l2_exact(&[Tens::from_raw(3), Tens::from_raw(4)])?.raw(),
        5
    );
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn wide_rms_against_integer_inequalities() -> Result {
    use numkit::BigUint;
    type F = Fixed256<0>;
    let mut seed = 927u64;
    for _ in 0..128 {
        let mut total = BigUint::ZERO;
        let xs: [F; 9] = core::array::from_fn(|_| {
            let words: [u64; 4] = core::array::from_fn(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 7;
                seed ^= seed << 17;
                seed
            });
            let [a, b, c, d] = words;
            F::from_raw([a, b, c, d >> 1])
        });
        for x in xs {
            let n = x
                .to_string()
                .parse::<BigUint>()
                .map_err(|e| e.to_string())?;
            total += &n * &n;
        }
        let q = (&total / 9u8).sqrt();
        let mid = &q * 2u8 + 1u8;
        let rounded = if &total * 4u8 > &mid * &mid * 9u8 {
            &q + 1u8
        } else {
            q.clone()
        };
        assert_eq!(F::rms(&xs)?.to_string(), rounded.to_string());
        assert_eq!(
            F::rms_round(&xs, Rounding::Down)?.0.to_string(),
            q.to_string()
        );
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn custom_context() -> Result {
    use numkit::{Context, Decimal};
    let mut cx = Context::new(2)?.with_rounding(Rounding::Ceiling);
    let xs = [Decimal::from(3), Decimal::from(4)];
    assert_eq!(cx.rms(&xs)?, Decimal::new(36, 1));
    assert_eq!(cx.status(), Status::INEXACT | Status::ROUNDED);
    let y = Decimal::new(1, i32::MAX);
    assert_eq!(
        Decimal::norm_l2_exact(&[y.clone(), Decimal::new(0, i32::MAX)])?,
        y
    );
    Ok(())
}

#[test]
fn constant_lengths() -> Result {
    type C = Fixed64<2>;
    const A: C = C::from_raw(300);
    const B: C = C::from_raw(400);
    const C2: Checked<C> = A.try_hypot(&B);
    const C3: Checked<C> = A.try_hypot3(&B, &C::from_raw(1200));
    assert_eq!(C2?, C::from_raw(500));
    assert_eq!(C3?, C::from_raw(1300));
    const UP: Checked<C> = A.try_hypot_round(&A, Rounding::Ceiling);
    const DOWN: Checked<C> = A.try_hypot3_round(&A, &C::ZERO, Rounding::Floor);
    assert_eq!(UP?.raw(), 425);
    assert_eq!(DOWN?.raw(), 424);
    const D: Bid64 = Bid64::ONE;
    const R: Bid64 = D.hypot(D);
    const T: (Bid64, Status) = D.hypot3_round(D, D, Rounding::Ceiling);
    assert_eq!(R, "1.414213562373095".parse()?);
    assert_eq!(T.0, "1.732050807568878".parse()?);
    assert_eq!(T.1, Status::INEXACT | Status::ROUNDED);
    const INVALID: (Dpd256, Status) =
        Dpd256::NAN.hypot3_round(Dpd256::INFINITY, Dpd256::SNAN, Rounding::Down);
    assert!(INVALID.0.is_nan() && !INVALID.0.is_signaling());
    assert_eq!(INVALID.1, Status::INVALID_OPERATION);
    assert_eq!(Dpd256::NAN.hypot(Dpd256::NEG_INFINITY), Dpd256::INFINITY);
    Ok(())
}

#[test]
fn distant_square_breaks_tie() -> Result {
    let tiny = Bid256::MIN_POSITIVE_SUBNORMAL;
    let one = Bid256::ONE;
    let (up, flags) = one.hypot_round(tiny, Rounding::Up);
    assert!(up > one);
    assert_eq!(flags, Status::ROUNDED | Status::INEXACT);
    assert_eq!(one.hypot_round(tiny, Rounding::Floor).0, one);
    let x = Scaled256::from_i128(3, i32::MIN);
    let y = Scaled256::from_i128(4, i32::MIN);
    let z = Scaled256::from_i128(1, i32::MAX);
    assert_eq!(x.try_hypot3(&y, &z)?, Scaled256::from_i128(5, i32::MIN));
    assert!(x.try_hypot3_round(&y, &z, Rounding::Up)? > x.try_hypot(&y)?);
    Ok(())
}
