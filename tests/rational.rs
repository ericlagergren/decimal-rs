//! Exact arithmetic, component boundaries and const evaluation.
use decimal::{ConversionError, Fixed256, Rational32, Rational64, Rational128, Rational256};

#[test]
fn endpoints() -> Result<(), ConversionError> {
    const X: Result<Rational64, ConversionError> =
        Rational64::from_integer(i64::MIN).checked_sub(Rational64::from_integer(i64::MIN));
    assert_eq!(X?, Rational64::ZERO);
    macro_rules! check {
        ($r:ident,$i:ty,$u:ty) => {{
            let min = $r::from_integer(<$i>::MIN);
            let max = $r::from_integer(<$i>::MAX);
            assert_eq!(min.checked_div(min)?, $r::ONE);
            assert_eq!(
                min.checked_div($r::from_integer(-1)),
                Err(ConversionError::Range)
            );
            assert_eq!(min.checked_add(max)?, $r::from_integer(-1));
            assert_eq!(max.checked_add($r::ONE), Err(ConversionError::Range));
            assert_eq!($r::new(0, <$u>::MAX)?, $r::ZERO);
            assert_eq!($r::new(0, 0), Err(ConversionError::DivisionByZero));
            assert_eq!(
                min.checked_div($r::ZERO),
                Err(ConversionError::DivisionByZero)
            );
            let h = $r::new(<$i>::MAX, 2)?;
            assert_eq!(h.checked_add(h)?, max);
            let x = $r::new(<$i>::MAX, <$u>::MAX)?;
            assert_eq!(x.checked_div(x)?, $r::ONE);
            assert!(x < h);
            assert_eq!(x.checked_recip(), Err(ConversionError::Range));
            let a = $r::new(<$i>::MAX, <$i>::MAX as $u - 1)?;
            assert_eq!(a.checked_mul(a.checked_recip()?)?, $r::ONE);
            assert_eq!(x.checked_mul(x), Err(ConversionError::Range));
        }};
    }
    check!(Rational32, i32, u32);
    check!(Rational64, i64, u64);
    check!(Rational128, i128, u128);
    Ok(())
}

#[test]
fn signed_grid() -> Result<(), ConversionError> {
    for a in -7..=7 {
        for b in 1..=6 {
            let x = Rational64::new(a, b)?;
            for c in -7..=7 {
                for d in 1..=6 {
                    let y = Rational64::new(c, d)?;
                    let t = a * d as i64;
                    let u = c * b as i64;
                    assert_eq!(x.cmp(&y), t.cmp(&u));
                    assert_eq!(x.checked_add(y)?, Rational64::new(t + u, b * d)?);
                    assert_eq!(x.checked_sub(y)?, Rational64::new(t - u, b * d)?);
                    assert_eq!(x.checked_mul(y)?, Rational64::new(a * c, b * d)?);
                    if c != 0 {
                        assert_eq!(
                            x.checked_div(y)?,
                            Rational64::new(t * c.signum(), u.unsigned_abs())?
                        );
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn all_words() -> Result<(), ConversionError> {
    type R = Rational256;
    type I = Fixed256<0>;
    const X: Result<R, ConversionError> = R::new(I::MIN, [0, 0, 0, 1 << 63]);
    assert_eq!(X?, R::from_integer(I::from_i128(-1)));
    assert_eq!(
        R::new(I::ZERO, [0; 4]),
        Err(ConversionError::DivisionByZero)
    );
    let x = R::new(I::MAX, [u64::MAX; 4])?;
    assert_eq!(x.checked_recip(), Err(ConversionError::Range));
    assert_eq!(x.checked_div(x)?, R::ONE);
    assert_eq!(x.checked_sub(x)?, R::ZERO);
    assert_eq!(x.checked_mul(x), Err(ConversionError::Range));
    let y = R::new(I::MAX, [2, 0, 0, 0])?;
    assert_eq!(y.checked_add(y)?, R::from_integer(I::MAX));
    let z = R::new(I::MIN, [u64::MAX; 4])?;
    assert_eq!(x.checked_add(z)?, R::new(I::from_i128(-1), [u64::MAX; 4])?);
    assert_eq!(
        R::from_integer(I::MIN).checked_mul(X?),
        Err(ConversionError::Range)
    );
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn promotion() -> Result<(), ConversionError> {
    use decimal::{BigInt, BigUint, Rational as R};
    let n = BigInt::from(1u8) << 1024usize;
    let d = BigUint::from(1u8) << 1024usize;
    let a = R::from_ratio(&n + 1u8, d.clone())?;
    let b = R::from_ratio(n.clone(), &d + 1u8)?;
    assert_eq!(&a * &b, R::ONE);
    assert_eq!(&a - &a, R::ZERO);
    assert_eq!((-a.clone()).checked_div(&a)?, -R::ONE);
    assert_eq!(
        a.checked_div(&R::ZERO),
        Err(ConversionError::DivisionByZero)
    );
    assert_eq!(&a - R::ONE, R::from_ratio(1.into(), d)?);
    let x = R::from_integer(i128::MIN);
    let z = &x * &x;
    assert_eq!(z.numerator(), BigInt::from(1u8) << 254usize);
    assert_eq!(z.checked_div(&x)?, x);
    assert_eq!(R::new(1, 3)? + R::new(1, 6)?, R::new(1, 2)?);
    assert_eq!(-R::ZERO, R::ZERO);
    Ok(())
}

#[test]
fn decimal_roundtrip() -> Result<(), ConversionError> {
    use decimal::{Fixed64, Rounding, Status, d64};
    type Cents = Fixed64<2>;
    const X: Result<Rational256, ConversionError> = Cents::from_raw(-125).to_rational();
    assert_eq!(Cents::from_rational_exact(X?)?.raw(), -125);
    let third = Rational64::new(1, 3)?.widen();
    assert_eq!(
        Cents::from_rational_exact(third),
        Err(ConversionError::Inexact)
    );
    let (v, status) = Cents::from_rational_round(third, Rounding::Ceiling)?;
    assert_eq!(v.raw(), 34);
    assert!(status.contains(Status::INEXACT));
    assert_eq!(d64::from_rational_exact(X?)?.to_rational()?, X?);
    assert_eq!(d64::NAN.to_rational(), Err(ConversionError::NonFinite));
    let half = Rational32::new(1, 8)?.widen();
    assert_eq!(
        Cents::from_rational_round(half, Rounding::HalfEven)?
            .0
            .raw(),
        12
    );
    assert_eq!(
        Cents::from_rational_round(half, Rounding::HalfUp)?.0.raw(),
        13
    );
    let tiny = Rational256::new(Fixed256::from_i128(1), [u64::MAX; 4])?;
    assert_eq!(Cents::from_rational_round(tiny, Rounding::Up)?.0.raw(), 1);
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn repeating() -> Result<(), Box<dyn std::error::Error>> {
    use decimal::{Context, Decimal, ExactDivisionError, Rational, Status};
    let x: Decimal = "-1.250".parse()?;
    let y = x.to_rational()?;
    assert_eq!(y, Rational::new(-5, 4)?);
    assert_eq!(y.to_decimal_exact()?, x);
    let z = Rational::new(1, 3)?;
    assert_eq!(
        z.to_decimal_exact(),
        Err(ExactDivisionError::NonTerminating)
    );
    let mut cx = Context::new(6)?;
    assert_eq!(z.to_decimal(&mut cx).to_string(), "0.333333");
    assert!(cx.status().contains(Status::INEXACT));
    assert_eq!(
        (&z * Rational::from_integer(3)).to_decimal_exact()?,
        Decimal::ONE
    );
    Ok(())
}

#[test]
fn closed_intervals() -> Result<(), ConversionError> {
    type R = Rational64;
    for a in -25..=25 {
        for b in a..=25 {
            let lo = R::new(a, 17)?;
            let hi = R::new(b, 17)?;
            let x = R::simplest_between(lo, hi)?;
            assert!(lo <= x && x <= hi);
            for q in 1..x.denominator() as i64 {
                assert!(-(-a * q).div_euclid(17) > (b * q).div_euclid(17));
            }
        }
    }
    assert_eq!(
        R::simplest_between(R::ONE, R::ZERO),
        Err(ConversionError::Invalid)
    );
    let pi = R::new(355, 113)?;
    assert_eq!(pi.limit_denominator(100)?, R::new(311, 99)?);
    assert_eq!(pi.convergents()?.count(), 3);
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn recover_third() -> Result<(), ConversionError> {
    use decimal::Rational as R;
    assert_eq!(
        R::simplest_between(&R::new(3333, 10000)?, &R::new(3334, 10000)?)?,
        R::new(1, 3)?
    );
    assert_eq!(R::new(-3, 2)?.limit_denominator(1)?, R::from_integer(-2));
    Ok(())
}

#[test]
fn bounded_oracle() -> Result<(), ConversionError> {
    use decimal::RationalRounding::{Ceiling, Floor, Nearest};
    type R = Rational32;
    for n in -14i32..=14 {
        for d in 1..=11 {
            let x = R::new(n, d)?;
            for (nb, db) in [(1, 3), (3, 1), (2, 2), (3, 3)] {
                let cap = (1 << nb) - 1;
                for mode in [Nearest, Floor, Ceiling] {
                    let best = (1..1i32 << db)
                        .flat_map(|q| (-cap..=cap).map(move |p| (p, q)))
                        .filter(|&(p, q)| match mode {
                            Nearest => true,
                            Floor => p * d as i32 <= n * q,
                            Ceiling => p * d as i32 >= n * q,
                        })
                        .min_by(|&(p, q), &(r, s)| {
                            let err = |a: i32, b: i32| (a * d as i32 - n * b).abs();
                            (err(p, q) * s, q, p).cmp(&(err(r, s) * q, s, r))
                        });
                    let expected = match best {
                        Some((p, q)) => R::new(p, q as u32),
                        None => Err(ConversionError::Range),
                    };
                    assert_eq!(
                        x.limit_bits(nb, db, mode),
                        expected,
                        "{n}/{d} {nb} {db} {mode:?}"
                    );
                }
            }
        }
    }
    let tiny = Rational256::new(Fixed256::from_i128(-1), [u64::MAX; 4])?;
    assert_eq!(tiny.limit_denominator(u64::MAX)?, Rational256::ZERO);
    assert_eq!(
        tiny.limit_denominator_round(3, Floor)?,
        Rational32::new(-1, 3)?.widen()
    );
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn big_bounds() -> Result<(), ConversionError> {
    use decimal::{
        Rational as R,
        RationalRounding::{Ceiling, Nearest},
    };
    let x = R::new(355, 113)?;
    assert_eq!(x.limit_bits(5, 3, Nearest)?, R::new(22, 7)?);
    assert_eq!(x.limit_bits(u32::MAX, u32::MAX, Nearest)?, x);
    assert_eq!(x.limit_bits(1, 3, Ceiling), Err(ConversionError::Range));
    Ok(())
}

#[test]
fn powers_and_rounding() -> Result<(), ConversionError> {
    use decimal::Rounding;
    type R = Rational128;
    let x = R::new(-5, 2)?;
    assert_eq!(x.checked_powi(-3)?, R::new(-8, 125)?);
    assert_eq!(x.checked_powi(3)?.cbrt_exact()?, x);
    assert_eq!(x.checked_powi(2)?.sqrt_exact()?, R::new(5, 2)?);
    assert_eq!(x.sqrt_exact(), Err(ConversionError::Invalid));
    assert_eq!(
        R::from_integer(2).sqrt_exact(),
        Err(ConversionError::Inexact)
    );
    assert_eq!(
        R::ZERO.checked_powi(-1),
        Err(ConversionError::DivisionByZero)
    );
    assert_eq!(R::ONE.checked_powi(i32::MIN)?, R::ONE);
    assert_eq!(x.round(Rounding::HalfEven), R::from_integer(-2));
    assert_eq!(x.floor(), R::from_integer(-3));
    assert_eq!(x.ceil(), x.trunc());
    assert_eq!(x.fract(), R::new(-1, 2)?);
    assert_eq!(x.checked_rem(R::new(3, 4)?)?, R::new(-1, 4)?);
    assert_eq!(
        R::from_integer(i128::MIN).checked_powi(2),
        Err(ConversionError::Range)
    );
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn large_roots() -> Result<(), ConversionError> {
    use decimal::Rational as R;
    let x = R::new(-11, 7)?.checked_powi(111)?;
    assert_eq!(x.checked_powi(3)?.cbrt_exact()?, x);
    assert_eq!(&x.trunc() + x.fract(), x);
    assert_eq!(x.checked_rem(&R::ONE)?, x.fract());
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn large_powers() -> Result<(), ConversionError> {
    use decimal::Rational as R;
    // The recurrence through reduced products, for widths around each
    // storage boundary and both parities and signs of the exponent.
    for (n, d) in [(1, 2), (-3, 2), (12, 35), (-10_007, 9_973), (i128::MIN, 81)] {
        let x = R::new(n, d.try_into().map_err(|_| ConversionError::Range)?)?;
        let mut y = R::ONE;
        for k in 0..70 {
            assert_eq!(x.checked_powi(k)?, y, "({n}/{d})^{k}");
            assert_eq!(x.checked_powi(-k)?, y.checked_recip()?, "({n}/{d})^-{k}");
            y *= &x;
        }
    }

    // The length of the result is bounded, not the exponent.
    for x in [R::ONE, -R::ONE] {
        assert_eq!(x.checked_powi(i32::MIN)?, R::ONE);
        assert_eq!(x.checked_powi(i32::MAX)?, x);
    }
    assert_eq!(R::ZERO.checked_powi(i32::MAX)?, R::ZERO);
    assert_eq!(R::ZERO.checked_powi(0)?, R::ONE);
    assert_eq!(
        R::ZERO.checked_powi(i32::MIN),
        Err(ConversionError::DivisionByZero)
    );
    for x in [R::new(3, 2)?, R::new(1, 2)?, R::from_integer(i128::MIN)] {
        for k in [i32::MIN, i32::MAX] {
            assert_eq!(x.checked_powi(k), Err(ConversionError::Range), "{x}^{k}");
        }
    }
    // 10,000,000 digits is 33,222,656 bits after rounding up.
    let long = R::new(1, 2)?.checked_powi(33_222_656)?;
    assert_eq!(long.denominator().bits(), 33_222_657);
    assert_eq!(
        R::new(1, 2)?.checked_powi(33_222_657),
        Err(ConversionError::Range)
    );
    Ok(())
}

#[test]
fn text_roundtrip() -> Result<(), ConversionError> {
    let x = Rational256::new(Fixed256::MIN, [u64::MAX; 4])?;
    assert_eq!(x.to_string().parse::<Rational256>()?, x);
    assert_eq!("-250/100".parse::<Rational32>()?.to_string(), "-5/2");
    for bad in ["", "/", "-", "-/3", "1/", "1/0", "2/-4", "3/4/5", " 2"] {
        assert!(bad.parse::<Rational64>().is_err());
    }
    #[cfg(feature = "alloc")]
    assert_eq!("-42/7".parse::<decimal::Rational>()?.to_string(), "-6");
    Ok(())
}

#[test]
fn bounded_context() -> Result<(), ConversionError> {
    use decimal::{
        RationalContext as C,
        RationalRounding::{Ceiling, Nearest},
        Status,
    };
    let cx = C::new(32, 32, Nearest)?;
    let x = Rational32::from_integer(i32::MAX);
    assert_eq!(x.checked_add(x), Err(ConversionError::Range));
    assert_eq!(x.add_round(x, cx)?, (x, Status::INEXACT | Status::ROUNDED));
    assert_eq!(
        x.add_round(x, C::new(32, 32, Ceiling)?),
        Err(ConversionError::Range)
    );
    assert_eq!(x.sub_round(x, cx)?, (Rational32::ZERO, Status::EMPTY));
    assert_eq!(
        x.div_round(Rational32::ZERO, cx),
        Err(ConversionError::DivisionByZero)
    );
    assert_eq!(
        Rational32::from_integer(i32::MIN)
            .mul_round(Rational32::ONE, cx)?
            .1,
        Status::EMPTY
    );
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn full_context() -> Result<(), ConversionError> {
    use decimal::{
        Rational, RationalContext,
        RationalRounding::{Ceiling, Floor, Nearest},
    };
    let a = Rational256::new(Fixed256::MAX, [u64::MAX; 4])?;
    let b = Rational256::new(
        Fixed256::from_raw([31, 15, 43, 1 << 62]),
        [5, 9, 1, 1 << 63],
    )?;
    let x = a.to_string().parse::<Rational>()?;
    let y = b.to_string().parse::<Rational>()?;
    for mode in [Nearest, Floor, Ceiling] {
        let cx = RationalContext::new(247, 249, mode)?;
        for ((p, f), (q, g)) in [
            (a.add_round(b, cx)?, cx.add(&x, &y)?),
            (a.sub_round(b, cx)?, cx.sub(&x, &y)?),
            (a.mul_round(b, cx)?, cx.mul(&x, &y)?),
            (a.div_round(b, cx)?, cx.div(&x, &y)?),
        ] {
            assert_eq!(p.to_string(), q.to_string());
            assert_eq!(f, g);
        }
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn wide_gcd_oracle() -> Result<(), ConversionError> {
    use decimal::{BigInt, BigUint, Rational};
    let mut seed = 8312u64;
    let mut word = || {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
        seed
    };
    for i in 0..2048 {
        let n = Fixed256::from_raw([word(), word(), word(), word()]);
        let d = match i % 4 {
            0 => [word() | 1, 0, 0, 0],
            1 => [0, 0, word(), word() | 1],
            2 => [0, word() | 1, 0, 0],
            _ => [word(), word(), word(), word() | 1],
        };
        let mut b = BigUint::ZERO;
        for x in d.into_iter().rev() {
            b = (b << 64usize) + x;
        }
        let a = n
            .to_string()
            .parse::<BigInt>()
            .map_err(|_| ConversionError::Invalid)?;
        assert_eq!(
            Rational256::new(n, d)?.to_string(),
            Rational::from_ratio(a, b)?.to_string()
        );
    }
    Ok(())
}

#[test]
fn wide_common_power() -> Result<(), ConversionError> {
    let a = Fixed256::from_raw([0, 0, 0, 3 << 50]);
    assert_eq!(
        Rational256::new(a, [0, 0, 0, 5 << 50])?,
        Rational32::new(3, 5)?.widen()
    );
    assert_eq!(
        Rational256::new(Fixed256::ZERO, [u64::MAX; 4])?,
        Rational256::ZERO
    );
    Ok(())
}

#[test]
fn word_sum_reduces_before_narrowing() -> Result<(), ConversionError> {
    type R = Rational64;
    let x = R::new(i64::MIN, u64::MAX)?;
    let y = R::new(i64::MIN, u64::MAX - 2)?;
    assert_eq!(x.checked_add(y), Err(ConversionError::Range));
    assert_eq!(x.checked_sub(y), Err(ConversionError::Range));
    assert_eq!(x.checked_div(x)?, R::ONE);
    assert_eq!(
        R::ZERO.checked_div(R::ZERO),
        Err(ConversionError::DivisionByZero)
    );
    assert_eq!(
        R::new(1, 3)?.checked_div(R::new(-1, 3)?)?,
        R::from_integer(-1)
    );
    let a = R::new(i64::MAX, 6)?;
    assert_eq!(a.checked_add(a)?, R::new(i64::MAX, 3)?);
    Ok(())
}

#[test]
fn native_products_match_wide() -> Result<(), ConversionError> {
    const Q: Result<Rational64, ConversionError> =
        Rational64::from_integer(i64::MIN).checked_div(Rational64::from_integer(-2));
    assert_eq!(Q?, Rational64::from_integer(1 << 62));
    macro_rules! check {
        ($r:ident,$i:ty,$u:ty) => {{
            let a = $r::new(<$i>::MIN, <$u>::MAX)?;
            let b = $r::new(<$i>::MIN, 1)?;
            let c = $r::new(1, <$u>::MAX)?;
            let d = $r::new(-1, <$u>::MAX)?;
            assert_eq!(a.checked_div(b)?, c);
            assert_eq!(a.checked_div(c)?, b);
            assert_eq!(b.checked_mul(c)?, a);
            assert_eq!(a.checked_div(d), Err(ConversionError::Range));
            assert_eq!(c.checked_mul(c), Err(ConversionError::Range));
            assert_eq!(a.checked_mul($r::ZERO)?, $r::ZERO);
            for x in [a, b, c, d] {
                for y in [a, b, c, d] {
                    if let Ok(p) = x.checked_mul(y) {
                        assert_eq!(p.widen(), x.widen().checked_mul(y.widen())?);
                    }
                    if let Ok(q) = x.checked_div(y) {
                        assert_eq!(q.widen(), x.widen().checked_div(y.widen())?);
                    }
                }
            }
        }};
    }
    check!(Rational32, i32, u32);
    check!(Rational64, i64, u64);
    check!(Rational128, i128, u128);
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn promoted_assignment() -> Result<(), ConversionError> {
    use decimal::{BigInt, BigUint, Rational};
    let p = BigInt::from(1u8) << 512usize;
    let d = BigUint::from(1u8) << 511usize;
    let mut x = Rational::from_ratio(&p + 1u8, d.clone())?;
    let y = Rational::from_ratio(&p - 1u8, d)?;
    let start = x.clone();
    x += &y;
    assert_eq!(x, Rational::from_integer(4));
    x -= y.clone();
    assert_eq!(x, start);
    x -= &start;
    assert_eq!(x, Rational::ZERO);
    x += y.clone();
    x *= &y.checked_recip()?;
    assert_eq!(x, Rational::ONE);
    x *= start.clone();
    assert_eq!(x, start);
    let mut n = Rational::from_ratio(p.clone(), 1u8.into())?;
    n -= Rational::from_ratio(&p + 1u8, 1u8.into())?;
    assert_eq!(n, Rational::from_integer(-1));
    n += Rational::from_ratio(&p + 1u8, 1u8.into())?;
    assert_eq!(n.numerator(), p);
    Ok(())
}

#[test]
fn decimal_denominators() -> Result<(), ConversionError> {
    use decimal::Fixed128;
    const EXACT: Result<Rational256, ConversionError> =
        Fixed128::<38>::from_raw(-125).to_rational();
    assert_eq!(EXACT?, Rational128::new(-1, 10u128.pow(38) / 125)?.widen());
    for n in [i128::MIN, -125, -1, 0, 1, 125, 1 << 126, i128::MAX] {
        let x = Fixed128::<38>::from_raw(n);
        assert_eq!(
            x.to_rational()?,
            Rational128::new(n, 10u128.pow(38))?.widen()
        );
        let wide = Fixed256::<62>::from_raw(Fixed256::<0>::from_i128(n).raw());
        let (a, b) = wide.to_ratio()?;
        assert_eq!(wide.to_rational()?, Rational256::new(a, b.raw())?);
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn decimal_ratio_oracle() -> Result<(), ConversionError> {
    use decimal::{Decimal, Rational};
    for n in [i128::MIN, -5, 0, 1, 25, 1 << 117, i128::MAX] {
        for scale in [-39, -1, 0, 1, 18, 37, 38, 39, 62, 183] {
            let x = Decimal::new(n, scale);
            let (a, b) = x.to_ratio()?;
            assert_eq!(x.to_rational()?, Rational::from_ratio(a, b)?);
        }
    }
    assert_eq!(
        Decimal::new(1, i32::MIN).to_rational(),
        Err(ConversionError::Range)
    );
    assert_eq!(Decimal::new(0, i32::MAX).to_rational()?, Rational::ZERO);
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn promoted_exact_cofactors() -> Result<(), ConversionError> {
    use decimal::{BigInt, BigUint, Rational};
    for bits in [255usize, 511, 512, 1024, 4096] {
        let n = (BigUint::from(1u8) << bits) - 1u8;
        let target = Rational::from_ratio(BigInt::from(-1), n.clone())?;
        for factor in [3u128, 42, 1 << 47, 1 << 127, u64::MAX as u128] {
            let x = Rational::from_ratio(BigInt::from(-1), &n * factor)?;
            let y = Rational::from_ratio(BigInt::from(factor), 1u8.into())?;
            assert_eq!(&x * &y, target);
            assert_eq!(&y * &x, target);
            assert_eq!(&x - &x, Rational::ZERO);
        }
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn shared_components_after_reciprocal() -> Result<(), ConversionError> {
    use decimal::{BigInt, BigUint, Rational};
    for bits in [128usize, 1535, 1536, 4096, 6144, 6145] {
        let p = (BigUint::from(1u8) << bits) - 1u8;
        let a = Rational::from_ratio(BigInt::from(-2), p.clone())?;
        let b = Rational::from_ratio(BigInt::from(4), p.clone())?;
        let ab = Rational::from_ratio(BigInt::from(-8), &p * &p)?;
        assert_eq!(&a * &b, ab);
        assert_eq!(a.checked_div(&b.checked_recip()?)?, ab);
        assert_eq!(
            &a.checked_recip()? * &b.checked_recip()?,
            ab.checked_recip()?
        );
        assert_eq!(&a * &a, Rational::from_ratio(BigInt::from(4), &p * &p)?);
        assert_eq!(&a * &Rational::ZERO, Rational::ZERO);
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn matched_crosses() -> Result<(), ConversionError> {
    use decimal::{BigInt, BigUint, Rational};
    for k in [60usize, 120, 127, 128, 129, 255, 256, 1024, 4096] {
        let n = BigUint::from(1u8) << k;
        let d = &n + 1u8;
        let x = Rational::from_ratio(BigInt::from(n.clone()), d.clone())?;
        let y = Rational::from_ratio(-BigInt::from(n.clone()), d.clone())?;
        assert_eq!(x.checked_div(&x.clone())?, Rational::ONE);
        assert_eq!(x.checked_div(&y)?, -Rational::ONE);
        assert_eq!(&x * &y.checked_recip()?, -Rational::ONE);
        // Only one pair matches. The other pair shares a nontrivial factor.
        let third = Rational::from_ratio(BigInt::from(&d * 3u8), n)?;
        assert_eq!(&x * &third, Rational::from_integer(3));
        assert_eq!(&third * &y, Rational::from_integer(-3));
        let p = Rational::from_ratio(BigInt::from(3u8), d)?;
        assert_eq!(x.checked_div(&p)?.numerator(), BigInt::from(1u8) << k);
        assert_eq!(x.checked_div(&p)?.denominator(), BigUint::from(3u8));
    }
    assert_eq!(
        Rational::ZERO.checked_div(&Rational::ZERO),
        Err(ConversionError::DivisionByZero)
    );
    let negative = Rational::new(-1, 7)?;
    assert_eq!(Rational::ZERO * &negative, Rational::ZERO);
    assert_eq!(negative * Rational::ZERO, Rational::ZERO);
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn inline_shared_products() -> Result<(), ConversionError> {
    use decimal::{BigInt, BigUint, Rational};
    let w = 1u128 << 64;
    for d in [1, w - 1, w, w + 1, u128::MAX] {
        for a in [0, 1, w - 1, w, w + 1, u128::MAX] {
            for c in [1, w - 1, w, w + 1, u128::MAX] {
                let x = Rational::from_ratio(-BigInt::from(a), d.into())?;
                let y = Rational::from_ratio(BigInt::from(c), d.into())?;
                let z = Rational::from_ratio(-BigInt::from(a) * c, BigUint::from(d) * d)?;
                assert_eq!(&x * &y, z);
                assert_eq!(x.checked_div(&y.checked_recip()?)?, z);
                assert_eq!(
                    &x * &x,
                    Rational::from_ratio(BigInt::from(a) * a, BigUint::from(d) * d)?
                );
            }
        }
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn promoted_common_denominator_products() -> Result<(), ConversionError> {
    use decimal::{BigInt, BigUint, Rational};
    for bits in [960usize, 961, 1024, 1025, 1985, 2048, 3841, 4096, 4097] {
        let d = (BigUint::from(1u8) << bits) - 1u8;
        let a = &d - 1u8;
        let b = &d - 2u8;
        let x = Rational::from_ratio(-BigInt::from(a.clone()), d.clone())?;
        let y = Rational::from_ratio(BigInt::from(b.clone()), d.clone())?;
        let z = &x * &y;
        assert_eq!(z.numerator(), -BigInt::from(a * b));
        assert_eq!(z.denominator(), &d * &d);
        assert_eq!(z, &y * &x);
        assert_eq!(z, x.checked_div(&y.checked_recip()?)?);
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn promoted_product_edges() -> Result<(), ConversionError> {
    use decimal::{BigInt, BigUint, Rational};
    for k in [1856usize, 1857, 2048, 2049, 3712, 3713, 3840, 4096, 4097] {
        let p = BigUint::from(1u8) << k;
        let a = &p - &p / 7919u32;
        let x = Rational::from_ratio(-BigInt::from(a.clone()), 1u8.into())?;
        for b in [&p - 1u8, &p - &p / 7907u32, &p >> 1usize, &p >> 65usize] {
            let y = Rational::from_ratio(BigInt::from(b.clone()), 1u8.into())?;
            assert_eq!((&x * &y).numerator(), -BigInt::from(&a * &b));
            assert_eq!((&x * &y).checked_div(&y)?, x);
        }
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn paired_product_and_general_constructor_agree() -> Result<(), ConversionError> {
    use std::collections::HashSet;

    use decimal::{BigInt, BigUint, Rational};

    for bits in [960usize, 961, 992, 993, 1024, 1025] {
        let d = (BigUint::from(1u8) << bits) - 1u8;
        let a = Rational::from_ratio(BigInt::from(&d - 1u8), d.clone())?;
        let b = Rational::from_ratio(-BigInt::from(&d - 2u8), d.clone())?;
        for rhs in [a.clone(), b] {
            let product = &a * &rhs;
            let expected = Rational::from_ratio(a.numerator() * rhs.numerator(), &d * &d)?;
            assert!(HashSet::from([expected.clone()]).contains(&product));
            assert_eq!(product.cmp(&expected), core::cmp::Ordering::Equal);
            assert_eq!(product.numerator(), expected.numerator());
            assert_eq!(product.denominator(), &d * &d);
            assert!(!product.is_integer());
            assert_eq!(product.checked_div(&a)?, rhs);
            assert_eq!(a.checked_div(&(-a.clone()))?, -Rational::ONE);
            assert_eq!(a.checked_div(&rhs.checked_recip()?)?, product);
            assert_eq!(&product * &product.checked_recip()?, Rational::ONE);
            assert_eq!(product - expected, Rational::ZERO);
        }
    }
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn inline_pair_boundaries() -> Result<(), ConversionError> {
    use std::hash::{DefaultHasher, Hash, Hasher};

    use decimal::{BigInt, BigUint, Rational};

    let hash = |v: &Rational| {
        let mut h = DefaultHasher::new();
        v.hash(&mut h);
        h.finish()
    };
    for bits in [63usize, 64, 65, 119, 127, 128, 129, 255, 256, 257] {
        let d = (BigUint::from(1u8) << bits) - 1u8;
        let a = Rational::from_ratio(-BigInt::from(&d - 1u8), d.clone())?;
        let b = Rational::from_ratio(BigInt::from(&d - 2u8), d.clone())?;
        for rhs in [a.clone(), b, a.checked_recip()?.checked_recip()?] {
            let z = &a * &rhs;
            let want = Rational::from_ratio(a.numerator() * rhs.numerator(), &d * &d)?;
            assert_eq!(z, want);
            assert_eq!(hash(&z), hash(&want));
            assert_eq!(z.checked_div(&rhs)?, a);
            assert_eq!(z.checked_recip()?.checked_recip()?, z);
            let mut t = z.clone();
            t -= &want;
            assert_eq!(t, Rational::ZERO);
            assert_eq!(-t, Rational::ZERO);
        }
        let n = Rational::from_ratio(BigInt::from(d.clone()), 1u8.into())?;
        assert!((&n * &n).is_integer());
        assert_eq!(&n * &Rational::ZERO, Rational::ZERO);
        assert_eq!(&n * &n.checked_recip()?, Rational::ONE);
    }
    Ok(())
}

/// Exercise both directions of the binary/decimal boundary, including
/// internally zero words, a promoted denominator and inline cancellation.
#[cfg(feature = "alloc")]
#[test]
fn promoted_decimal_roundtrip() -> Result<(), Box<dyn std::error::Error>> {
    use decimal::{BigUint, Decimal, Rational};

    for bits in [127usize, 128, 232, 256, 2048, 4096, 8192] {
        let n = (BigUint::from(1u8) << bits) + 1u8;
        for exp in [-135, 0, 57] {
            let x = Decimal::from_parts(true, n.clone(), exp)?;
            let r = x.to_rational()?;
            let (a, b) = x.to_ratio()?;
            assert_eq!(r.numerator(), a);
            assert_eq!(r.denominator(), b);
            assert_eq!(r.to_decimal_exact()?, x);
            assert_eq!(&r * &r.checked_recip()?, Rational::ONE);
        }
    }
    Ok(())
}
