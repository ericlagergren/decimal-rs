//! Runtime-scale arithmetic across scale and coefficient boundaries.
use std::hash::{DefaultHasher, Hash, Hasher};

use numkit::{ConversionError, DecimalArithmetic, DecimalConvert, Rounding, Scaled96, Scaled128};

fn hash(x: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

macro_rules! cases {
    ($test:ident, $t:ident, $make:expr, $min:expr, $max:expr) => {
        #[test]
        fn $test() -> Result<(), ConversionError> {
            type T = $t;
            let n = $make;
            let x = n(12345, 2)?;
            let y = n(6789, 3)?;
            assert_eq!(x.try_add(&y)?.to_string(), "130.239");
            assert_eq!(x.try_sub(&y)?.to_string(), "116.661");
            assert_eq!(x.checked_mul_exact(y)?.scale(), 5);
            assert_eq!(n(5, 1)?.checked_div_exact(n(2, 0)?)?, n(25, 2)?);
            assert_eq!(
                n(1, 0)?.checked_div_exact(n(3, 0)?),
                Err(ConversionError::Inexact)
            );
            assert_eq!(
                x.checked_div_to(n(2, 0)?, 2, Rounding::HalfEven)?,
                n(6172, 2)?
            );
            assert_eq!(
                n(-1, 0)?.checked_div_to(n(8, 0)?, 2, Rounding::Floor)?,
                n(-13, 2)?
            );
            assert_eq!(
                x.try_div(&T::default()),
                Err(ConversionError::DivisionByZero)
            );
            assert_eq!(
                x.try_rem(&T::default()),
                Err(ConversionError::DivisionByZero)
            );
            assert_eq!(x.rescale_exact(1), Err(ConversionError::Inexact));
            assert_eq!(x.rescale(1, Rounding::HalfUp)?, n(1235, 1)?);
            let z: T = "123.4500".parse()?;
            assert_eq!(z.scale(), 4);
            assert_eq!(x, z);
            assert_eq!(hash(x), hash(z));
            assert_eq!(hash(n(0, -100)?), hash(n(0, 100)?));
            let min = n($min, 0)?;
            assert_eq!(min.checked_neg(), Err(ConversionError::Range));
            assert_eq!(min.checked_sub(min)?, T::default());
            assert_eq!(n($max, 0)?.to_string().parse(), Ok(n($max, 0)?));
            let large = n(1, i32::MIN)?;
            let small = n(3, i32::MAX)?;
            // The input exponent gap plus the output scale is exactly ±2^32.
            assert_eq!(
                large.checked_div_to(small, 1, Rounding::HalfEven),
                Err(ConversionError::Range)
            );
            let tiny = small.checked_div_to(large, -1, Rounding::Up)?;
            assert_eq!((tiny.raw(), tiny.scale()), (1, -1));
            assert_eq!(large.checked_rem(small)?, n(1, i32::MAX)?);
            assert_eq!(small.checked_rem(large)?, small);
            assert!(large.checked_add(small).is_err());
            assert_eq!(large.try_sin(), Err(ConversionError::Range));
            assert_eq!(large.try_exp(), Err(ConversionError::Range));
            assert_eq!(large.to_string().parse(), Ok(large));
            assert_eq!(small.to_string().parse(), Ok(small));
            assert_eq!(large.checked_mul_exact(n(1, -1)?)?.raw(), 10);
            assert_eq!(small.checked_mul(n(1, 1)?, Rounding::Up)?, n(1, i32::MAX)?);
            #[cfg(feature = "alloc")]
            {
                use numkit::Decimal;
                assert_eq!(T::try_from(&Decimal::from(z))?, z);
                assert_eq!(T::round_from(&Decimal::from(min), Rounding::HalfEven)?, min);
            }
            Ok(())
        }
    };
}

cases!(
    scaled96,
    Scaled96,
    Scaled96::new,
    -(1i128 << 95),
    (1i128 << 95) - 1
);

cases!(
    scaled128,
    Scaled128,
    |m, s| Ok::<_, ConversionError>(Scaled128::new(m, s)),
    i128::MIN,
    i128::MAX
);

#[test]
fn full_coefficient() -> Result<(), ConversionError> {
    let large = Scaled128::new(i128::MAX, 8);
    let tiny = Scaled128::new(1, 8);
    assert_eq!(large.checked_mul_exact(tiny)?.coefficient(), i128::MAX);
    assert_eq!(large.checked_div_exact(tiny)?.coefficient(), i128::MAX);
    assert_eq!(
        large.checked_mul_exact(large),
        Err(ConversionError::Inexact)
    );
    assert_eq!(large.try_mul_add(&Scaled128::new(-1, 0), &large)?.raw(), 0);
    let x = Scaled96::new(42, i32::MIN)?;
    assert_eq!(
        Scaled96::try_from_exact(&Scaled128::try_from_exact(&x)?)?,
        x
    );
    Ok(())
}

#[test]
fn quotient_scale_and_endpoints() -> Result<(), ConversionError> {
    let n = Scaled128::new;
    let even = Rounding::HalfEven;
    let a = n(i128::MIN, -17);
    let b = n(i128::MIN, 5);
    for v in [a.checked_div_exact(b)?, a.checked_div(b, even)?] {
        assert_eq!((v.raw(), v.scale()), (1, -22));
    }
    let v = n(-7, 11).checked_div_exact(n(7, -2))?;
    assert_eq!((v.raw(), v.scale()), (-1, 13));
    let v = a.checked_div_to(b, -10, even)?;
    assert_eq!((v.raw(), v.scale()), (1_000_000_000_000, -10));
    assert_eq!(
        a.checked_div_to(n(-1, 0), -17, even),
        Err(ConversionError::Range)
    );
    assert_eq!(a.checked_div_to(n(1, 0), -17, even)?, a);
    assert_eq!(
        n(0, 0).checked_div_to(n(0, 0), 0, even),
        Err(ConversionError::DivisionByZero)
    );
    // The shifted numerator is wider than u128 and exactly halfway.
    let d = 1i128 << 126;
    let x = n(5 * (d >> 2), 0);
    assert_eq!(x.checked_div_to(n(d, 0), 1, even)?.raw(), 12);
    assert_eq!(x.checked_div_to(n(d, 0), 1, Rounding::HalfUp)?.raw(), 13);
    let den = Scaled96::new(2, 0)?;
    let v = Scaled96::new(1, 0)?.checked_div_to(den, 28, even)?;
    assert_eq!((v.raw(), v.scale()), (5 * 10i128.pow(27), 28));
    assert_eq!(v.checked_div_to(den, 30, even), Err(ConversionError::Range));
    Ok(())
}

/// Compare with a single exact rational rounding, including both sides
/// of the direct path and the two-limb denominator boundary.
#[cfg(feature = "alloc")]
#[test]
fn rational_quotients() {
    use num_bigint::BigInt;
    let modes = [
        Rounding::HalfEven,
        Rounding::HalfUp,
        Rounding::HalfDown,
        Rounding::HalfCeiling,
        Rounding::HalfFloor,
        Rounding::Down,
        Rounding::Up,
        Rounding::Floor,
        Rounding::Ceiling,
        Rounding::ZeroFiveUp,
    ];
    let limb = 1i128 << 64;
    for shift in [-1i32, 0, 1, 12, 37, 38, 39, 40, 57, 58, 76, 77, 78] {
        for a in [i128::MIN, -1, 0, 1, 5, limb + 1, i128::MAX] {
            for b in [i128::MIN, -3, 1, 2, limb - 1, limb, limb + 1, i128::MAX] {
                let neg = (a < 0) != (b < 0);
                let ten = BigInt::from(10);
                let n = BigInt::from(a.unsigned_abs()) * ten.pow(shift.max(0) as u32);
                let d = BigInt::from(b.unsigned_abs()) * ten.pow((-shift).max(0) as u32);
                let q = &n / &d;
                let r = &n % &d;
                let twice = &r + &r;
                let last = u8::try_from(&q % &ten).unwrap();
                for mode in modes {
                    let inc = r != BigInt::from(0)
                        && match mode {
                            Rounding::HalfEven => twice > d || (twice == d && last % 2 != 0),
                            Rounding::HalfUp => twice >= d,
                            Rounding::HalfDown => twice > d,
                            Rounding::HalfCeiling => twice > d || (twice == d && !neg),
                            Rounding::HalfFloor => twice > d || (twice == d && neg),
                            Rounding::Down => false,
                            Rounding::Up => true,
                            Rounding::Floor => neg,
                            Rounding::Ceiling => !neg,
                            Rounding::ZeroFiveUp => last == 0 || last == 5,
                        };
                    let m = &q + u8::from(inc);
                    let out = shift - 7;
                    let want = i128::try_from(if neg { -m } else { m })
                        .map(|c| (c, out))
                        .map_err(|_| ConversionError::Range);
                    let got = Scaled128::new(a, -4)
                        .checked_div_to(Scaled128::new(b, 3), out, mode)
                        .map(|v| (v.raw(), v.scale()));
                    assert_eq!(got, want, "{a}/{b}, shift {shift}, {mode:?}");
                }
            }
        }
    }
}

#[test]
fn compact_scaled128_storage() {
    const EDGE: Scaled128 = Scaled128::new(i128::MIN + 7, i32::MAX);
    const RAW: i128 = EDGE.coefficient();
    assert_eq!(RAW, i128::MIN + 7);
    assert_eq!(size_of::<[Scaled128; 3]>(), 60);
    assert_eq!(Scaled128::default(), Scaled128::ZERO);
    assert_eq!(Scaled128::MIN.raw(), i128::MIN);
    assert_eq!(Scaled128::MAX.raw(), i128::MAX);
    for bit in 0..128 {
        let c = 1i128 << bit;
        let pair = [Scaled128::new(c, i32::MIN), Scaled128::new(!c, i32::MAX)];
        assert_eq!((pair[0].raw(), pair[0].scale()), (c, i32::MIN));
        assert_eq!((pair[1].raw(), pair[1].scale()), (!c, i32::MAX));
    }
    let x = Scaled128::new(-123, 4);
    assert_eq!(
        format!("{x:?}"),
        "Scaled128 { coefficient: -123, scale: 4 }"
    );
}
