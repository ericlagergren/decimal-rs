//! Validate precision and sign handling independently of the compact path.
#![cfg(test)]
use numkit::{ConversionError, Numeric, NumericPrecision};

fn check<const P: i16, const S: i16>()
where
    (): NumericPrecision<P>,
{
    let limit = 10i128.pow(P as u32);
    let convert = |x| Numeric::<P, S>::from_i128(x).unwrap();
    let expected = |x: i128| {
        if x.unsigned_abs() >= limit as u128 {
            Err(ConversionError::Range)
        } else {
            Ok(convert(x))
        }
    };
    let bounds = [
        1 - limit,
        2 - limit,
        -limit / 2,
        -1,
        0,
        1,
        limit / 2,
        limit - 2,
        limit - 1,
    ];
    let verify = |x: i128, y: i128| {
        let (a, b) = (convert(x), convert(y));
        assert_eq!(a.checked_add(b), expected(x + y));
        assert_eq!(a.checked_sub(b), expected(x - y));
    };
    for x in bounds {
        for y in bounds {
            verify(x, y);
        }
    }
    let mut seed = 917203u64;
    let mut sample = || {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed as i128) % (limit * 2 - 1) - limit + 1
    };
    for _ in 0..1024 {
        verify(sample(), sample());
    }
}

#[test]
fn precision_and_byte_boundaries() {
    macro_rules! cases {($($p:literal),*)=>{$(
        check::<$p,-3>();
        check::<$p,2>();
    )*}}
    cases!(
        1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19
    );
}

#[test]
fn const_and_wide_controls() {
    macro_rules! edges {($($p:literal),*)=>{$({
        type T=Numeric<$p,2>;
        const CANCEL:Result<T,ConversionError>=T::MIN.checked_add(T::MAX);
        const HIGH:Result<T,ConversionError>=T::MAX.checked_sub(T::MIN);
        const LOW:Result<T,ConversionError>=T::MIN.checked_add(T::MIN);
        assert_eq!(CANCEL, Ok(T::ZERO));
        assert_eq!(HIGH,Err(ConversionError::Range));
        assert_eq!(LOW,Err(ConversionError::Range));
    })*}}
    edges!(9, 10, 18, 19, 38, 39, 76);
}
