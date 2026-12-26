//! Real arithmetic, adaptive precision and domain handling.

use numkit::{Context, Decimal, QuadraticSurd, Rational};
use numkit_real::{ComputableReal, Real, RealError};

type Result = core::result::Result<(), Box<dyn std::error::Error>>;

#[test]
fn roots_and_exact_inputs() -> Result {
    let x = Real::from(2).sqrt();
    let source: &dyn ComputableReal = &x;
    assert_eq!(source.enclose(5)?.to_string(), "[1.41421, 1.41422]");
    let fine = x.enclose(100)?;
    let mut cx = Context::new(210)?;
    assert!(fine.width_with(&mut cx)? <= Decimal::new(1, 100));
    assert!(fine.square_with(&mut cx)?.contains(Decimal::from(2)));
    let surd = QuadraticSurd::sqrt(Rational::from_integer(2))?;
    assert_eq!(Real::from(surd).enclose(100)?, fine);
    let third = Real::from(Rational::new(1, 3)?);
    assert_eq!(third.enclose(3)?.to_string(), "[0.333, 0.334]");
    assert!((third * Real::from(3)).enclose(4)?.contains(Decimal::ONE));
    assert!(Real::try_from(Decimal::NAN).is_err());
    Ok(())
}

#[test]
fn adaptive_cancellation() -> Result {
    let huge = Real::try_from(Decimal::new(1, -50))?;
    let gap = (huge.clone() + Real::from(1)) - huge;
    let x = -Real::from(2) / gap;
    assert_eq!(x.enclose_with_limit(3, 25), Err(RealError::Unresolved));
    assert!(x.enclose(3)?.contains(Decimal::from(-2)));
    Ok(())
}

#[test]
fn widths_meet_the_requested_tolerance() -> Result {
    let root = Real::from(2).sqrt();
    let huge = Real::try_from(Decimal::new(1, -40))?;
    // The first two straddle a grid point, so rounding them to the grid
    // would double the width. The last needs more than the initial precision.
    for (x, digits) in [
        (root.clone() * root.clone(), 3),
        (Real::from(1).exp().ln(), 20),
        (huge * root, 5),
    ] {
        let y = x.enclose(digits)?;
        assert!(!y.is_singleton());
        let (lo, hi) = y.as_bounds();
        assert!(hi - lo <= Decimal::new(1, i32::try_from(digits)?), "{y}");
    }
    Ok(())
}

#[test]
fn limits_and_domains() -> Result {
    assert_eq!(Real::from(-1).sqrt().enclose(4), Err(RealError::Domain));
    assert_eq!(
        (Real::from(1) / Real::from(0)).enclose(3),
        Err(RealError::Domain)
    );
    assert_eq!(Real::from(2).enclose(usize::MAX), Err(RealError::Limit));
    assert_eq!(
        Real::from(1).enclose_with_limit(1, numkit::MAX_PRECISION + 1),
        Err(RealError::Limit)
    );
    let mut x = Real::from(1);
    for _ in 0..256 {
        x = x.clone() * x;
    }
    assert!(x.enclose(0)?.contains(Decimal::ONE));
    assert_eq!(x.sqrt().enclose(1), Err(RealError::Limit));
    Ok(())
}

/// Borrowed operands, assignments and iterators build the same expressions.
#[test]
fn operators() -> Result {
    let (a, b) = (Real::from(7), Real::from(2).sqrt());
    macro_rules! same {
        ($op:tt $assign:tt) => {
            let want = (a.clone() $op b.clone()).enclose(20)?;
            let mut x = a.clone();
            x $assign &b;
            let mut y = a.clone();
            y $assign b.clone();
            for z in [&a $op &b, a.clone() $op &b, &a $op b.clone(), x, y] {
                assert_eq!(z.enclose(20)?, want);
            }
        };
    }
    same!(+ +=);
    same!(- -=);
    same!(* *=);
    same!(/ /=);
    assert_eq!((-&a).enclose(3)?.to_string(), "[-7, -7]");
    let empty: [Real; 0] = [];
    assert_eq!(
        empty.iter().sum::<Real>().enclose(3)?,
        Real::from(0).enclose(3)?
    );
    assert_eq!(
        empty.iter().product::<Real>().enclose(3)?,
        Real::from(1).enclose(3)?
    );
    let product: Real = (1..=5).map(Real::from).product();
    assert!(product.enclose(3)?.contains(Decimal::from(120)));
    // The operands form a balanced tree, well inside the nesting limit.
    let sum: Real = (1..=1000).map(Real::from).sum();
    assert!(sum.enclose(3)?.contains(Decimal::from(500_500)));
    // Subtraction order is irrelevant here, but term order must not change.
    let mixed: Real = [a.clone(), -a, b.clone()].iter().sum();
    assert_eq!(mixed.enclose(9)?, b.enclose(9)?);
    Ok(())
}
