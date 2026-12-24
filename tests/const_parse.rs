//! Const syntax, quantum, block boundaries and sticky digits.
use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, ParseError,
    Rounding, Scaled96, Scaled128, Scaled256, Status,
};

#[test]
fn ieee() -> Result<(), Box<dyn std::error::Error>> {
    macro_rules! check {
        ($($ty:ty),+) => {$({
            type T=$ty;
            const X:Result<T,ConversionError>=T::const_parse_exact("+1.0e+0");
            const ZERO:Result<T,ConversionError>=T::const_parse_quantum("-0.00");
            const SNAN:Result<(T,Status),ParseError>=T::const_parse_round("-SnAn42",Rounding::Floor);
            assert_eq!(X?,T::ONE);
            assert_eq!(ZERO?.to_string(),"-0.00");
            assert!(SNAN?.0.is_signaling() && SNAN?.0.is_sign_negative());
            assert_eq!(SNAN?.1,Status::EMPTY);
            assert_eq!(T::parse_exact("iNFiniTY")?,T::INFINITY);
        })+};
    }
    check!(
        Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
    );
    for s in [
        "",
        ".",
        "+",
        "e3",
        "1e+",
        "1e-",
        "0.1.2",
        "1.2E3e4",
        "1e9223372036854775808",
        "-1e-9223372036854775808",
        "İnf",
        "NaNé",
        "1é",
        "x🦀",
        "sNaN.5",
        "１２",
    ] {
        assert_eq!(Bid64::parse_exact(s), Err(ConversionError::Invalid), "{s}");
    }
    Ok(())
}

#[test]
fn fixed() -> Result<(), ConversionError> {
    macro_rules! check {
        ($($ty:ty),+) => {$({
            type T=$ty;
            const X:Result<T,ConversionError>=T::const_parse_exact("000+1");
            const Y:Result<T,ConversionError>=T::const_parse_round(".01230e2",Rounding::Up);
            const Z:Result<T,ConversionError>=T::const_parse_quantum("1.23");
            assert_eq!(X,Err(ConversionError::Invalid));
            assert_eq!(Y?,Z?);
            assert_eq!(Z?.to_string(),"1.23");
            assert_eq!(T::parse_exact("-Infinity"),Err(ConversionError::NonFinite));
        })+};
    }
    check!(Fixed32<2>,Fixed64<2>,Fixed96<2>,Fixed128<2>,Fixed256<2>,Numeric<6,2>,Compact64,Scaled96,Scaled128,Scaled256,DotNetDecimal);
    type T = Fixed64<2>;
    assert_eq!(T::parse_quantum("1.230"), Err(ConversionError::Inexact));
    assert_eq!(T::parse_quantum("-0.00"), Err(ConversionError::Inexact));
    assert_eq!(T::parse_exact("1.230")?.raw(), 123);
    assert_eq!(T::parse_exact("1.235"), Err(ConversionError::Inexact));
    assert_eq!(T::parse_round("1.245", Rounding::HalfEven)?.raw(), 124);
    assert_eq!(
        T::parse_round(&format!("1.245{}1", "0".repeat(1024)), Rounding::HalfEven)?.raw(),
        125
    );
    assert!(DotNetDecimal::parse_quantum("-0.00")?.is_sign_negative());
    for n in [
        1, 18, 19, 20, 37, 38, 39, 56, 57, 58, 69, 70, 75, 76, 77, 78, 79, 100,
    ] {
        let s = format!("1{}e-{}", "0".repeat(n - 1), n - 1);
        assert_eq!(Fixed256::<0>::parse_exact(&s)?, Fixed256::from_i128(1));
        if n <= 76 {
            let digits = "9".repeat(n);
            assert_eq!(Numeric::<76, 0>::parse_exact(&digits)?.to_string(), digits);
        }
    }
    Ok(())
}

/// Constant and runtime parsers share all results, including errors and flags.
#[test]
fn runtime_matches_constant() {
    let digits = "31415926535897932384626433832795028841971";
    let mut texts: Vec<String> = [
        "", "-", ".", "inf", "-0.00", "nan12", "1e", "1e+x", "0e9999",
    ]
    .map(String::from)
    .into();
    for n in 1..=digits.len() {
        for point in 0..=n {
            let (a, b) = digits[..n].split_at(point);
            for (sign, tail) in [("", ""), ("-", ""), ("+", "e-7"), ("-", "E12"), ("", "x")] {
                texts.push(format!("{sign}{a}.{b}{tail}"));
            }
        }
    }
    macro_rules! check {
        ($($ty:ty),+) => {$({
            type T=$ty;
            for s in &texts {
                assert_eq!(format!("{:?}",T::parse_exact(s)),format!("{:?}",T::const_parse_exact(s)),"{s}");
                assert_eq!(format!("{:?}",T::parse_quantum(s)),format!("{:?}",T::const_parse_quantum(s)),"{s}");
                for r in [Rounding::HalfEven,Rounding::Floor] {
                    assert_eq!(format!("{:?}",T::parse_round(s,r)),format!("{:?}",T::const_parse_round(s,r)),"{s}");
                }
                let (mut a,mut b)=([T::ZERO],[T::ZERO]);
                assert_eq!(T::batch_parse_exact(&[s],&mut a),T::const_batch_parse_exact(&[s],&mut b),"{s}");
                assert_eq!(a[0].to_string(),b[0].to_string());
            }
        })+};
    }
    check!(
        Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
    );
    check!(Fixed32<2>,Fixed64<2>,Fixed96<9>,Fixed128<19>,Fixed256<18>,Numeric<6,2>,Numeric<76,18>,Compact64,Scaled96,Scaled128,Scaled256,DotNetDecimal);
}
