//! Contracts for the two signed runtime-scale widths.
use super::{ConversionError, Scaled96, Scaled128, candidate};

/// Every coefficient and scale, including the asymmetric minimum.
#[kani::proof]
fn runtime_fields() {
    let c: i128 = kani::any();
    let s: i32 = kani::any();
    let a = Scaled128::new(c, s);
    let fields = a.fields();
    assert_eq!(a.raw(), c);
    assert_eq!(a.scale(), s);
    assert_eq!(fields.neg, c < 0);
    assert_eq!(fields.coeff, c.unsigned_abs());
    assert_eq!(i128::from(fields.exp) + i128::from(s), 0);
    let neg = a.checked_neg().map(|v| (v.raw(), v.scale()));
    assert_eq!(
        neg,
        c.checked_neg()
            .map(|n| (n, s))
            .ok_or(ConversionError::Range)
    );
    let b = Scaled96::new(c, s);
    let limit = 1i128 << 95;
    assert_eq!(b.is_ok(), (-limit..limit).contains(&c));
    match b {
        Err(e) => assert_eq!(e, ConversionError::Range),
        Ok(x) => {
            assert_eq!((x.raw(), x.scale()), (c, s));
            let f = x.fields();
            assert_eq!(
                (f.neg, f.coeff, f.exp),
                (fields.neg, fields.coeff, fields.exp)
            );
            let neg = x.checked_neg().map(|v| (v.raw(), v.scale()));
            assert_eq!(
                neg,
                if c == -limit {
                    Err(ConversionError::Range)
                } else {
                    Ok((-c, s))
                }
            );
        }
    }
}

/// Prove maximality using an independent, arbitrary competing scale.
/// Include all adjusted exponents reachable from bounded and alloc inputs.
#[kani::proof]
fn runtime_candidate() {
    let preferred: i64 = kani::any();
    let adjusted: i64 = kani::any();
    let digits = if kani::any() {
        29
    } else if kani::any() {
        39
    } else {
        77
    };
    kani::assume(adjusted >= i64::MIN + 77);
    let ceiling = preferred.max(i64::from(i32::MIN));
    let valid = |s: i32| {
        i64::from(s) <= ceiling && i128::from(adjusted) + i128::from(s) < i128::from(digits)
    };
    let other: i32 = kani::any();
    match candidate(preferred, adjusted, digits) {
        Ok(s) => {
            assert!(valid(s));
            assert!(!valid(other) || other <= s);
        }
        Err(e) => {
            assert_eq!(e, ConversionError::Range);
            assert!(!valid(other));
        }
    }
}
