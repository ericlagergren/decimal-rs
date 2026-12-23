//! Independent signed arithmetic in radix 2^64. Each column is evaluated
//! in i128, with a signed top digit so that overflow is a range test.
use super::{ConversionError, Fixed256, Wide};

/// The coefficient operations use no decimal shifts.
type T = Fixed256<2>;

/// Add or subtract the lower three unsigned columns, then combine the
/// signed high column and the carry (+1) or borrow (-1) without wrapping.
fn reference(a: [u64; 4], b: [u64; 4], sub: bool) -> Result<[u64; 4], ConversionError> {
    let mut out = [0; 4];
    let mut carry = 0i128;
    for i in 0..3 {
        let x = i128::from(a[i]);
        let y = i128::from(b[i]);
        let column = if sub { x - y } else { x + y } + carry;
        out[i] = column as u64;
        carry = column >> 64;
    }
    let x = i128::from(a[3] as i64);
    let y = i128::from(b[3] as i64);
    let top = if sub { x - y } else { x + y } + carry;
    out[3] = i64::try_from(top).map_err(|_| ConversionError::Range)? as u64;
    Ok(out)
}

/// Cover both operations, including every pair that must signal overflow.
#[kani::proof]
#[kani::unwind(33)]
fn add_sub_256() {
    let (a, b) = (kani::any(), kani::any());
    let (x, y) = (T::from_raw(a), T::from_raw(b));
    assert_eq!(x.checked_add(y).map(T::raw), reference(a, b, false));
    assert_eq!(x.checked_sub(y).map(T::raw), reference(a, b, true));
}

/// Check the stored layout, signed ordering and unary negation.
#[kani::proof]
#[kani::unwind(33)]
fn signed_words_256() {
    let (a, b) = (kani::any(), kani::any());
    let (x, y) = (T::from_raw(a), T::from_raw(b));
    let key = |[lo, mid, hi, sign]: [u64; 4]| (sign as i64, hi, mid, lo);
    assert_eq!(x.raw(), a);
    assert_eq!(x.is_sign_negative(), (a[3] as i64) < 0);
    assert_eq!(x.cmp(&y), key(a).cmp(&key(b)));
    assert_eq!(x.checked_neg().map(T::raw), reference([0; 4], a, true));
    let n: i128 = kani::any();
    let high = if n < 0 { u64::MAX } else { 0 };
    assert_eq!(
        T::from_i128(n).raw(),
        [n as u64, (n >> 64) as u64, high, high]
    );
}

/// A U512 magnitude fits when its high half is zero and the low half
/// fits i256, allowing the additional negative endpoint. Characterize
/// the returned magnitude independently by modular addition to zero.
#[kani::proof]
#[kani::unwind(65)]
fn narrow_256() {
    let a: [u64; 8] = kani::any();
    let neg = kani::any();
    let [l, m, h, top, u, v, w, z] = a;
    let fits =
        (u | v | w | z) == 0 && (top < (1 << 63) || (neg && top == (1 << 63) && (l | m | h) == 0));
    match T::narrow(Wide::from_limbs(a), neg) {
        Err(e) => {
            assert!(!fits);
            assert_eq!(e, ConversionError::Range);
        }
        Ok(x) => {
            assert!(fits);
            assert_eq!(x.is_sign_negative(), neg && (top | l | m | h) != 0);
            let words = x.raw();
            if neg {
                let mut carry = 0u128;
                for i in 0..4 {
                    let sum = u128::from(words[i]) + u128::from(a[i]) + carry;
                    assert_eq!(sum as u64, 0);
                    carry = sum >> 64;
                }
            } else {
                assert_eq!(words, [l, m, h, top]);
            }
            let decoded = x.fields();
            assert_eq!(decoded.m.into_limbs(), a);
            assert_eq!(decoded.neg, x.is_sign_negative());
            assert_eq!(decoded.e, -2);
            assert!(!decoded.tail);
        }
    }
}
