//! Runtime-scale arithmetic across scale and coefficient boundaries.
use std::hash::{DefaultHasher, Hash, Hasher};

use decimal::{ConversionError, DecimalMath, Rounding, Scaled96};

fn hash(x: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

macro_rules! cases {
    ($test:ident, $t:ident, $min:expr, $max:expr) => {
        #[test]
        fn $test() -> Result<(), ConversionError> {
            type T = $t;
            let n = T::new;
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
                use decimal::Decimal;
                assert_eq!(T::try_from(&Decimal::from(z))?, z);
                assert_eq!(T::round_from(&Decimal::from(min), Rounding::HalfEven)?, min);
            }
            Ok(())
        }
    };
}

cases!(scaled96, Scaled96, -(1i128 << 95), (1i128 << 95) - 1);
