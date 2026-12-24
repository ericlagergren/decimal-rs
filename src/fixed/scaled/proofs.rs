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
    let compact: bool = kani::any();
    let digits = if compact {
        17
    } else if kani::any() {
        29
    } else if kani::any() {
        39
    } else {
        77
    };
    kani::assume(adjusted >= i64::MIN + 77);
    let (min, max) = if compact {
        (-128, 127)
    } else {
        (i32::MIN, i32::MAX)
    };
    let ceiling = preferred.max(i64::from(min));
    let valid = |s: i32| {
        s >= min
            && s <= max
            && i64::from(s) <= ceiling
            && i128::from(adjusted) + i128::from(s) < i128::from(digits)
    };
    let other: i32 = kani::any();
    match candidate(preferred, adjusted, digits, min, max) {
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

/// Independently check packing in both directions and the asymmetric boundary.
#[kani::proof]
fn compact64_roundtrip() {
    use super::Compact64;
    let c: i128 = kani::any();
    let s: i32 = kani::any();
    let x = Compact64::new(c, s);
    assert_eq!(
        x.is_ok(),
        (-(1i128 << 55)..(1i128 << 55)).contains(&c) && (-128..128).contains(&s)
    );
    if let Ok(x) = x {
        assert_eq!((x.raw(), x.scale()), (c, s));
        assert_eq!(x.checked_neg().is_err(), c == -(1i128 << 55));
    }
    let bits: u64 = kani::any();
    let y = Compact64::from_bits(bits);
    assert_eq!(
        Compact64::new(y.raw(), y.scale()).map(Compact64::to_bits),
        Ok(bits)
    );
}

/// No two coefficient byte strings alias, even at the extreme scales.
#[kani::proof]
fn scaled128_storage() {
    let coefficient: [u8; 16] = kani::any();
    let scale: i32 = kani::any();
    let x = Scaled128 { coefficient, scale };
    let y = Scaled128::new(x.raw(), x.scale());
    assert_eq!(y.coefficient, coefficient);
    assert_eq!(y.scale, scale);
    assert_eq!(x.raw(), i128::from_ne_bytes(coefficient));
}

/// The shortcut either returns the exact signed sum at the original
/// scale or delegates. Check both encodings of narrow signed ranges.
#[kani::proof]
fn direct_signed_sums() {
    use super::Compact64;
    let (a, b, s, sub): (i128, i128, i32, bool) = kani::any();
    let exact = if sub {
        a.checked_sub(b)
    } else {
        a.checked_add(b)
    };
    let x = Scaled128::new(a, s);
    let y = Scaled128::new(b, s);
    assert_eq!(
        x.direct_sum(y, sub).map(|z| (z.raw(), z.scale())),
        exact.map(|m| (m, s))
    );
    macro_rules! narrow {
        ($ty:ident,$bits:literal) => {
            if let (Ok(x), Ok(y)) = ($ty::new(a, s), $ty::new(b, s)) {
                let limit = 1i128 << ($bits - 1);
                let want = exact.filter(|n| (-limit..limit).contains(n));
                assert_eq!(
                    x.direct_sum(y, sub).map(|z| (z.raw(), z.scale())),
                    want.map(|m| (m, s))
                );
            }
        };
    }
    narrow!(Scaled96, 96);
    narrow!(Compact64, 56);
}

/// Check caller-visible signed inputs across a one-place scale change.
/// Two i32 coefficients, even with one expanded by ten, fit signed 56 bits.
#[kani::proof]
fn short_mixed_sums() {
    use super::Compact64;
    let (a, b, sub): (i32, i32, bool) = kani::any();
    let (x, y) = (i128::from(a), i128::from(b));
    let signed = if sub { -y } else { y };
    macro_rules! check {
        ($a:expr, $b:expr) => {{
            let (lhs, rhs) = ($a, $b);
            let z = lhs.direct_sum(rhs, sub);
            assert_eq!(z.map(|v| (v.raw(), v.scale())), Some((10 * x + signed, 3)));
        }};
    }
    check!(Compact64::new(x, 2).unwrap(), Compact64::new(y, 3).unwrap());
    check!(Scaled96::new(x, 2).unwrap(), Scaled96::new(y, 3).unwrap());
    check!(Scaled128::new(x, 2), Scaled128::new(y, 3));
}
