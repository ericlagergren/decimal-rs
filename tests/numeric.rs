//! NUMERIC precision applies at every destination boundary.
use decimal::{
    ConversionError as Error, DecimalConvert, DecimalRound, ExactDot, ExactSum, Fixed256, Numeric,
    PostgresNumeric, Rounding::HalfEven, Scaled96,
};
type Money = Numeric<5, 2>;

#[test]
fn precision_after_rounding() -> Result<(), Error> {
    for sign in ["", "-"] {
        let x = format!("{sign}999.995").parse::<Scaled96>()?;
        assert_eq!(Money::try_from_rounded(&x, HalfEven), Err(Error::Range));
        assert_eq!(Money::try_from_exact(&x), Err(Error::Inexact));
        let y = format!("{sign}999.994").parse::<Scaled96>()?;
        let limit = if sign.is_empty() {
            Money::MAX
        } else {
            Money::MIN
        };
        assert_eq!(Money::try_from_rounded(&y, HalfEven)?, limit);
        assert_eq!(limit.try_round_to_int(HalfEven), Err(Error::Range));
        assert_eq!(limit.checked_add(limit), Err(Error::Range));
        assert_eq!(
            limit.checked_mul_add(Money::try_from(2)?, limit.checked_neg()?, HalfEven)?,
            limit
        );
    }
    assert_eq!(Money::MAX.to_string(), "999.99");
    assert_eq!(Money::from_i128(100000), Err(Error::Range));
    assert_eq!(Money::MIN.checked_neg()?, Money::MAX);
    assert_eq!("1000.00".parse::<Money>(), Err(Error::Range));
    let mut buf = [0; 48];
    let bytes = Fixed256::<2>::from_i128(100000).write_pg_numeric(&mut buf)?;
    assert_eq!(Money::from_pg_numeric(bytes), Err(Error::Range));
    Ok(())
}

#[test]
fn reductions_and_scale_changes() -> Result<(), Error> {
    let mut sum = ExactSum::<Money>::new();
    sum.push(Money::MAX)?;
    sum.push(Money::MAX)?;
    assert_eq!(sum.finish(), Err(Error::Range));
    let mut dot = ExactDot::<Money>::new();
    dot.add_product(Money::MAX, Money::MAX)?;
    dot.add_product(Money::MIN, Money::MAX)?;
    assert_eq!(dot.finish_round::<2>(HalfEven)?, Money::ZERO);
    let a = Money::try_from(100)?;
    assert_eq!(a.rescale_exact::<4>(), Err(Error::Range));
    assert_eq!(a.checked_mul_to::<2, 0>(a, HalfEven)?.to_string(), "10000");
    assert_eq!(Numeric::<2, -2>::MAX.to_string(), "9900");
    assert_eq!(Numeric::<2, 4>::MIN.to_string(), "-0.0099");
    assert_eq!(Numeric::<76, 0>::MAX.to_string(), "9".repeat(76));
    assert_eq!(
        Numeric::<76, 0>::from_raw(Fixed256::<0>::MIN.raw()),
        Err(Error::Range)
    );
    Ok(())
}

#[test]
fn precision_in_shared_operations() -> Result<(), Error> {
    const OVERFLOW: Result<Money, Error> =
        Money::MAX.checked_mul_add_mul(Money::MAX, Money::ZERO, Money::MAX, HalfEven);
    assert_eq!(OVERFLOW, Err(Error::Range));
    let cent = Money::from_i128(1)?;
    assert_eq!(Money::MAX.checked_div_int(cent), Err(Error::Range));
    assert_eq!(
        Money::MAX.split()?,
        (Money::try_from(999)?, Money::from_i128(99)?)
    );
    assert!(Money::MAX.fits_precision_scale(5, 2));
    assert!(!Money::MAX.fits_precision_scale(4, 2));
    Ok(())
}

/// Check the full precision domain against independent integer powers, including
/// the first value outside both decimal bounds. No scale participates in storage.
#[test]
fn minimal_signed_storage() {
    use ruint::aliases::U256;

    fn check<const P: i16>()
    where
        (): decimal::NumericPrecision<P>,
    {
        let bytes = size_of::<Numeric<P, 0>>();
        let limit = U256::from(10).pow(U256::from(P as u16));
        assert!(limit <= U256::ONE << (8 * bytes - 1));
        assert!(bytes == 1 || limit > U256::ONE << (8 * bytes - 9));
        assert_eq!(size_of::<[Numeric<P, -3>; 3]>(), 3 * bytes);
        let max = Numeric::<P, 0>::MAX;
        let min = Numeric::<P, 0>::MIN;
        assert_eq!(max.raw(), (limit - U256::ONE).into_limbs());
        assert_eq!(min.raw(), (U256::ONE.wrapping_sub(limit)).into_limbs());
        assert!(min < Numeric::ZERO && Numeric::ZERO < max);
        for n in [min, Numeric::ZERO, max] {
            assert_eq!(Numeric::from_raw(n.raw()), Ok(n));
            assert_eq!(n.into_fixed().raw(), n.raw());
            assert_eq!(n.checked_add(Numeric::ZERO), Ok(n));
            assert_eq!(n.checked_sub(n), Ok(Numeric::ZERO));
        }
        for outside in [limit, limit.wrapping_neg()] {
            assert_eq!(
                Numeric::<P, 0>::from_raw(outside.into_limbs()),
                Err(Error::Range)
            );
        }
        assert_eq!(min.checked_neg(), Ok(max));
        assert_eq!(max.checked_add(max), Err(Error::Range));
        assert_eq!(min.checked_sub(max), Err(Error::Range));
    }
    macro_rules! all {
        ($($p:literal),+ $(,)?) => { $(check::<$p>();)+ };
    }
    all!(
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
        26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48,
        49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 71,
        72, 73, 74, 75, 76,
    );
}

#[test]
fn odd_width_sign_extension_and_arithmetic() -> Result<(), Error> {
    type N = Numeric<19, -2>;
    const NEG: Result<N, Error> = N::MAX.checked_neg();
    const ZERO: Result<N, Error> = N::MIN.checked_add(N::MAX);
    const HIGH: [u64; 4] = N::MIN.raw();
    assert_eq!(size_of::<N>(), 9);
    assert_eq!(NEG?, N::MIN);
    assert_eq!(ZERO?, N::ZERO);
    assert_eq!(HIGH, Fixed256::<0>::from_i128(1 - 10i128.pow(19)).raw());
    assert_eq!(N::MAX.checked_sub(N::MIN), Err(Error::Range));
    for c in [i128::MIN, i128::MAX] {
        assert_eq!(Numeric::<38, 0>::from_i128(c), Err(Error::Range));
        assert_eq!(
            Numeric::<39, 0>::from_i128(c)?.into_fixed(),
            Fixed256::from_i128(c)
        );
    }
    for bit in 0..63 {
        let c = 1i128 << bit;
        let a = N::from_i128(c)?;
        let b = N::from_i128(-c)?;
        assert_eq!(a.checked_add(b)?, N::ZERO);
        assert_eq!(a.checked_sub(b)?, N::from_i128(2 * c)?);
        assert_eq!(b.into_fixed(), Fixed256::from_i128(-c));
    }
    Ok(())
}

/// Compare against the original wide kernels, including their error variants.
fn compare_kernels<const P: i16, const S: i16>()
where
    (): decimal::NumericPrecision<P>,
{
    use decimal::{DecimalClassify, Rounding};
    let limit = Numeric::<P, S>::MAX;
    let mut values = vec![limit, Numeric::MIN, Numeric::ZERO];
    for i in [
        1,
        2,
        5,
        8,
        25,
        50,
        100,
        101,
        150,
        199,
        i128::MAX,
        10i128.pow(37),
    ] {
        for n in [i, -i] {
            if let Ok(x) = Numeric::from_i128(n) {
                values.push(x);
            }
        }
    }
    let narrow = |z: Fixed256<S>| Numeric::<P, S>::from_raw(z.raw());
    for (i, &a) in values.iter().enumerate() {
        for (j, &b) in values.iter().enumerate() {
            let c = values[(i + j) % values.len()];
            let (x, y, z) = (a.into_fixed(), b.into_fixed(), c.into_fixed());
            assert_eq!(a.cmp(&b), x.cmp(&y));
            assert_eq!(a.total_cmp_abs(&b), x.total_cmp_abs(&y));
            assert_eq!(a.checked_rem(b), x.checked_rem(y).and_then(narrow));
            for r in [
                Rounding::Down,
                Rounding::Up,
                Rounding::HalfUp,
                Rounding::HalfDown,
                HalfEven,
                Rounding::Ceiling,
                Rounding::Floor,
                Rounding::ZeroFiveUp,
            ] {
                assert_eq!(a.checked_mul(b, r), x.checked_mul(y, r).and_then(narrow));
                assert_eq!(
                    a.checked_mul_add(b, c, r),
                    x.checked_mul_add(y, z, r).and_then(narrow)
                );
                assert_eq!(
                    a.checked_div(b, r),
                    x.checked_div(y, r).and_then(narrow),
                    "{P} {S} {x:?}/{y:?} {r:?}"
                );
            }
        }
    }
}

#[test]
fn compact_and_wide_kernels() {
    compare_kernels::<1, 0>();
    compare_kernels::<9, 2>();
    compare_kernels::<18, 2>();
    compare_kernels::<19, -2>();
    compare_kernels::<38, 2>();
    compare_kernels::<38, 38>();
    compare_kernels::<38, { i16::MAX }>();
    compare_kernels::<38, { i16::MIN }>();
    compare_kernels::<39, 2>();
    compare_kernels::<76, 76>();
    compare_kernels::<76, -76>();
    compare_kernels::<76, { i16::MAX }>();
    compare_kernels::<76, { i16::MIN }>();
}
