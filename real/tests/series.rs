//! Reference values generated independently with mpmath at 120 digits.

use decimal::Decimal;
use decimal_real::{Real, RealError};

#[test]
fn elementary_enclosures() -> Result<(), Box<dyn std::error::Error>> {
    for (x, reference) in [
        (
            Real::pi(),
            "3.141592653589793238462643383279502884197169399375105820974944592307816406286208998628034825342117067982148",
        ),
        (
            Real::e(),
            "2.718281828459045235360287471352662497757247093699959574966967627724076630353547594571382178525166427427466",
        ),
        (
            Real::from(2).ln(),
            "0.693147180559945309417232121458176568075500134360255254120680009493393621969694715605863326996418687542001",
        ),
        (
            Real::from(1).sin(),
            "0.841470984807896506652502321630298999622563060798371065672751709991910404391239668948639743543052695854349",
        ),
        (
            Real::from(1).cos(),
            "0.540302305868139717400936607442976603732310420617922227670097255381100394774471764517951856087183089343571",
        ),
        (
            Real::from(-15).exp(),
            "0.000000305902320501825788371479497702289639370820780818559116559261827397858431374011158158454028625705730",
        ),
    ] {
        let y = x.enclose(100)?;
        let (lo, hi) = y.as_bounds();
        assert!(hi - lo <= Decimal::new(1, 100));
        assert!(y.contains(reference.parse()?), "{y} vs {reference}");
    }
    Ok(())
}

#[test]
fn identities() -> Result<(), RealError> {
    let pi = Real::pi();
    for (x, n) in [
        (pi.clone().sin(), 0),
        (pi.clone().cos(), -1),
        ((pi / Real::from(2)).sin(), 1),
        (Real::from(0).cos(), 1),
        (Real::from(1).ln(), 0),
        (Real::from(-23).exp().ln(), -23),
        (Real::from(256).ln().exp(), 256),
    ] {
        let y = x.enclose(30)?;
        assert!(y.contains(Decimal::from(n)), "{y} vs {n}");
    }
    Ok(())
}

#[test]
fn limits_and_domains() -> Result<(), Box<dyn std::error::Error>> {
    for n in [0, -1] {
        assert_eq!(Real::from(n).ln().enclose(8), Err(RealError::Domain));
    }
    let edge = -Real::from(i32::MIN);
    let y = edge.clone().sin().enclose(20)?;
    assert!(y.contains("-0.97131017579293924282514516".parse()?));
    let large = edge + Real::from(1);
    assert_eq!(large.clone().cos().enclose(8), Err(RealError::Limit));
    assert_eq!(large.exp().enclose(8), Err(RealError::Limit));
    Ok(())
}

#[test]
fn refine_before_rejecting_a_broad_argument() -> Result<(), Box<dyn std::error::Error>> {
    let huge = Real::try_from(Decimal::new(1, -50))?;
    let one = (huge.clone() + Real::from(1)) - huge;
    assert!(one.clone().ln().enclose(8)?.contains(Decimal::ZERO));
    assert!(
        one.sin()
            .enclose(8)?
            .contains("0.8414709848078965".parse()?)
    );
    Ok(())
}
