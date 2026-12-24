//! Native alignment must preserve the preferred quantum or retry exactly.
use decimal::{Compact64, ConversionError, Scaled96, Scaled128};

#[test]
fn mixed_signed_sums() -> Result<(), ConversionError> {
    macro_rules! check {
        ($t:ty) => {{
            type T = $t;
            let x = T::parse_quantum("-1.2")?;
            let y = T::parse_quantum("1.2000")?;
            for z in [x.checked_add(y)?, y.checked_add(x)?] {
                assert_eq!((z.raw(), z.scale()), (0, 4));
            }
            assert_eq!(x.checked_sub(y)?.raw(), -24000);
            assert_eq!(y.checked_sub(x)?.raw(), 24000);
            let z = T::parse_exact(&format!("0e{}", -i64::from(T::MIN_SCALE)))?;
            let tiny = T::parse_exact(&format!("1e-{}", T::MAX_SCALE))?;
            assert_eq!(z.checked_sub(tiny)?.raw(), -1);
            assert_eq!(tiny.checked_add(z)?.scale(), T::MAX_SCALE);
            assert!(T::MAX.checked_add(tiny).is_err());
        }};
    }
    check!(Compact64);
    check!(Scaled96);
    check!(Scaled128);
    Ok(())
}

#[test]
fn expansion_overflows_before_cancellation() -> Result<(), ConversionError> {
    const X: Scaled128 = Scaled128::new(2, 0);
    const Y: Scaled128 = Scaled128::new(i128::MIN, 38);
    const Z: Result<Scaled128, ConversionError> = X.checked_add(Y);
    assert_eq!(
        (Z?.raw(), Z?.scale()),
        (29858816539530768268312696284115894272, 38)
    );
    let x = Scaled128::new(1, 0);
    assert_eq!(
        x.checked_sub(Scaled128::new(1, 38))?.raw(),
        10i128.pow(38) - 1
    );
    assert!(x.checked_sub(Scaled128::new(1, 39)).is_err());
    Ok(())
}

#[test]
fn alternating_scales() -> Result<(), ConversionError> {
    macro_rules! pairs {
        ($ty:ty) => {{
            type D = $ty;
            let a = D::parse_quantum("-21474836.48")?;
            let b = D::parse_quantum("2147483.647")?;
            for (x, y, sum, diff, s) in [
                (a, a, -4294967296i128, 0i128, 2),
                (a, b, -19327352833, -23622320127, 3),
                (b, b, 4294967294, 0, 3),
                (b, a, -19327352833, 23622320127, 3),
            ] {
                let (p, q) = (x.checked_add(y)?, x.checked_sub(y)?);
                assert_eq!(
                    (p.raw(), p.scale()),
                    (D::parse_exact(&format!("{sum}e-{s}"))?.raw(), s)
                );
                assert_eq!(
                    (q.raw(), q.scale()),
                    (D::parse_exact(&format!("{diff}e-{s}"))?.raw(), s)
                );
            }
        }};
    }
    pairs!(Compact64);
    pairs!(Scaled96);
    pairs!(Scaled128);
    pairs!(decimal::Scaled256);
    Ok(())
}
