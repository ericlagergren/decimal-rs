//! Decimal identity, including redundant interchange encodings.
use std::{
    fmt::Debug,
    hash::{DefaultHasher, Hash, Hasher},
    str::FromStr,
};

use decimal::{
    ConversionError, DecimalFloat, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Finite, ParseError, Total,
    d32, d64, d96, d128, d256,
};

fn hash(x: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    x.hash(&mut h);
    h.finish()
}

fn keys<T>() -> Result<(), ConversionError>
where
    T: DecimalFloat + FromStr<Err = ParseError> + Debug,
    Total<T>: Hash,
    Finite<T>: Hash,
{
    let values = [
        "-NaN12",
        "-sNaN4",
        "-Infinity",
        "-12",
        "-12.00",
        "-0",
        "-0.00",
        "0.00",
        "0",
        "12.00",
        "12",
        "Infinity",
        "sNaN4",
        "NaN12",
        "NaN13",
    ]
    .map(str::parse::<Total<T>>);
    for (i, a) in values.iter().enumerate() {
        let a = a.as_ref().map_err(|_| ConversionError::Invalid)?;
        for (j, b) in values.iter().enumerate() {
            let b = b.as_ref().map_err(|_| ConversionError::Invalid)?;
            assert_eq!(a.cmp(b), i.cmp(&j));
            assert_eq!(a == b, i == j);
        }
    }
    for (x, y) in [
        ("0", "-0.00"),
        ("1", "1.00"),
        ("-12", "-12.00"),
        ("1000", "1E+3"),
    ] {
        let (a, b) = (x.parse::<Finite<T>>()?, y.parse::<Finite<T>>()?);
        assert_eq!(a, b);
        assert!(a.cmp(&b).is_eq());
        assert_eq!(hash(&a), hash(&b));
        assert_ne!(Total::new(a.into_inner()), Total::new(b.into_inner()));
    }
    for s in ["Infinity", "-Infinity", "NaN", "-sNaN1"] {
        assert_eq!(s.parse::<Finite<T>>(), Err(ConversionError::NonFinite));
    }
    Ok(())
}

#[test]
fn decimal_keys() -> Result<(), ConversionError> {
    keys::<d32>()?;
    keys::<d64>()?;
    keys::<d96>()?;
    keys::<d128>()?;
    keys::<d256>()?;
    keys::<Dpd32>()?;
    keys::<Dpd64>()?;
    keys::<Dpd96>()?;
    keys::<Dpd128>()?;
    keys::<Dpd256>()?;
    #[cfg(feature = "alloc")]
    keys::<decimal::Decimal>()?;
    Ok(())
}

#[test]
fn redundant_bits() -> Result<(), ConversionError> {
    let x = Dpd64::from_bits(Dpd64::ZERO.to_bits() | 0x3ff);
    assert!(!x.is_canonical());
    assert_eq!(Total::new(x), Total::new(x.canonical()));
    assert_eq!(hash(&Total::new(x)), hash(&Total::new(x.canonical())));
    assert_eq!(hash(&Finite::new(x)?), hash(&Finite::new(x.canonical())?));
    assert_eq!(Total::from(x).into_inner().to_bits(), x.to_bits());

    let y = d32::from_bits(d32::INFINITY.to_bits() | 0x1234);
    assert_eq!(Total::new(y), Total::new(d32::INFINITY));
    assert_eq!(hash(&Total::new(y)), hash(&Total::new(d32::INFINITY)));
    Ok(())
}

#[test]
fn finite_arithmetic() -> Result<(), ConversionError> {
    let max = Finite::new(d64::MAX)?;
    let zero = Finite::new(-d64::ZERO)?;
    let one = Finite::new(d64::ONE)?;
    let two = one.try_add(&one)?;
    assert_eq!(two.try_sub(&one)?, one);
    assert_eq!(two.try_div(&two)?, one);
    assert_eq!(two.try_mul_add(&one, &one)?.to_string(), "3");
    assert_eq!(max.try_mul(&two), Err(ConversionError::NonFinite));
    assert_eq!(one.try_div(&zero), Err(ConversionError::DivisionByZero));
    assert_eq!(zero.try_rem(&zero), Err(ConversionError::DivisionByZero));
    Ok(())
}

#[cfg(feature = "alloc")]
#[test]
fn promoted_coefficients() -> Result<(), ConversionError> {
    type F = Finite<decimal::Decimal>;
    let a = "123456789123456789123456789123456789123456789".parse::<F>()?;
    let b = "123456789123456789123456789123456789123456789.000".parse::<F>()?;
    assert_eq!(a, b);
    assert_eq!(hash(&a), hash(&b));
    assert_eq!(a.try_div(&b)?.into_inner(), decimal::Decimal::ONE);
    Ok(())
}
