//! Bit-precise checks on the implementation. Run with `cargo kani --features alloc`.

use core::cmp::Ordering;

use crate::{ConversionError, DotNetDecimal, Fixed96, Rounding};

/// Check sign extension and range rejection for every possible input.
#[kani::proof]
fn fixed96_all_signed_inputs() {
    let n: i128 = kani::any();
    let z = Fixed96::<2>::from_raw(n);
    // A signed 96-bit integer has 33 equal leading bits in an i128.
    let fits = n.leading_ones() >= 33 || n.leading_zeros() >= 33;
    match z {
        Ok(v) => {
            assert!(fits);
            assert_eq!(v.raw(), n);
        }
        Err(e) => {
            assert!(!fits);
            assert!(matches!(e, ConversionError::Range));
        }
    }
}

/// Verify acceptance and reconstruction of all four-word layouts.
#[kani::proof]
fn net_all_bit_patterns() {
    let words: [u32; 4] = kani::any();
    let flags = words[3];
    let sign = flags >= 1 << 31;
    let scale = (flags >> 16) as u8;
    let valid = scale <= 28 && flags == ((u32::from(sign) << 31) + (u32::from(scale) << 16));
    let decoded = DotNetDecimal::from_bits(words);
    assert_eq!(decoded.is_ok(), valid);
    if let Ok(n) = decoded {
        assert_eq!(n.is_sign_negative(), sign);
        assert_eq!(n.scale(), scale);
        let m = u128::from(words[0]) + (u128::from(words[1]) << 32) + (u128::from(words[2]) << 64);
        assert_eq!(n.coefficient(), m);
        assert_eq!(DotNetDecimal::new(sign, m, scale).unwrap().to_bits(), words);
    }
}

/// Compare each rounding decision with its mathematical rule.
#[kani::proof]
fn increment_all_modes() {
    let neg: bool = kani::any();
    let last: u8 = kani::any();
    kani::assume(last < 10);
    let cmp: i8 = kani::any();
    let side = cmp.cmp(&0);
    let odd = matches!(last, 1 | 3 | 5 | 7 | 9);
    // Preconditions of increment: a nonzero tail and its relation to half.
    let expected = match side {
        Ordering::Less => false,
        Ordering::Greater => true,
        Ordering::Equal => odd,
    };
    assert_eq!(Rounding::HalfEven.increment(neg, last, side), expected);
    assert_eq!(Rounding::HalfUp.increment(neg, last, side), cmp >= 0);
    assert_eq!(Rounding::HalfDown.increment(neg, last, side), cmp > 0);
    assert_eq!(Rounding::Ceiling.increment(neg, last, side), !neg);
    assert_eq!(Rounding::Floor.increment(neg, last, side), neg);
    assert!(Rounding::Up.increment(neg, last, side));
    assert!(!Rounding::Down.increment(neg, last, side));
    assert_eq!(
        Rounding::ZeroFiveUp.increment(neg, last, side),
        last % 5 == 0
    );
}

/// Fixed64 and Fixed96 additions and differences fit inside an i128.
/// Check both directions of the contract, including rejecting every overflow.
macro_rules! narrow_arithmetic {
    ($proof:ident, $ty:ty, $bits:literal, $construct:expr) => {
        /// Compare checked results with the wider exact sum and difference.
        #[kani::proof]
        #[kani::unwind(3)]
        fn $proof() {
            let a: $ty = ($construct)();
            let b: $ty = ($construct)();
            let (x, y) = (i128::from(a.raw()), i128::from(b.raw()));
            for (got, exact) in [(a.checked_add(b), x + y), (a.checked_sub(b), x - y)] {
                let fits = (-(1i128 << ($bits - 1))..(1i128 << ($bits - 1))).contains(&exact);
                match got {
                    Ok(z) => {
                        assert!(fits);
                        assert_eq!(i128::from(z.raw()), exact)
                    }
                    Err(e) => {
                        assert!(!fits);
                        assert!(matches!(e, ConversionError::Range))
                    }
                }
            }
        }
    };
}

narrow_arithmetic!(add_sub_64, crate::Fixed64<2>, 64, || {
    crate::Fixed64::<2>::from_raw(kani::any())
});
narrow_arithmetic!(add_sub_96, Fixed96<2>, 96, || Fixed96::<2>::from_raw(
    kani::any::<i128>() >> 32
)
.unwrap());

/// Check signed overflow at the full intermediate width.
#[kani::proof]
fn add_sub_128() {
    use crate::Fixed128;
    let (x, y): (i128, i128) = kani::any();
    let (a, b) = (Fixed128::<2>::from_raw(x), Fixed128::<2>::from_raw(y));
    let (sum, diff) = (x.wrapping_add(y), x.wrapping_sub(y));
    // Independent sign-bit specification of signed two's complement overflow.
    let plus_overflow = ((x ^ sum) & (y ^ sum)) < 0;
    let minus_overflow = ((x ^ y) & (x ^ diff)) < 0;
    let plus = a.checked_add(b).map(Fixed128::raw);
    let minus = a.checked_sub(b).map(Fixed128::raw);
    assert_eq!(
        plus,
        if plus_overflow {
            Err(ConversionError::Range)
        } else {
            Ok(sum)
        }
    );
    assert_eq!(
        minus,
        if minus_overflow {
            Err(ConversionError::Range)
        } else {
            Ok(diff)
        }
    );
}

/// Check both signs including the asymmetric minimum magnitude.
#[kani::proof]
fn signed_magnitudes() {
    let n: u128 = kani::any();
    let neg: bool = kani::any();
    let z = crate::fixed::signed(n, neg);
    let fits = if neg {
        n <= i128::MIN.unsigned_abs()
    } else {
        n <= i128::MAX as u128
    };
    assert_eq!(z.is_ok(), fits);
    if let Ok(m) = z {
        assert_eq!(m.unsigned_abs(), n);
        assert_eq!(m < 0, neg && n != 0);
    }
}

#[cfg(feature = "alloc")]
/// Compare the bit-length estimate to the exact decimal intervals.
#[kani::proof]
fn compact_digits() {
    let x: u128 = kani::any();
    let digits = crate::coeff::compact_digits(x);
    assert!((1..=39).contains(&digits));
    // These are the defining inequalities for the base-ten digit count.
    assert!(digits == 1 || x >= crate::coeff::POW10[digits - 1]);
    assert!(digits == 39 || x < crate::coeff::POW10[digits]);
}

mod interchange;

/// Check dispatch at both boundaries for all i64 shifts and all U512s.
/// The bytewise comparisons can iterate over 64 bytes and one exit check.
#[kani::proof]
#[kani::unwind(65)]
fn cut_boundary() {
    use crate::bounded::{Value, Wide};

    let limbs: [u64; 8] = kani::any();
    let tail = kani::any();
    let n: i64 = kani::any();
    let v = Value {
        m: Wide::from_limbs(limbs),
        tail,
        neg: kani::any(),
        e: kani::any(),
    };
    match v.cut_boundary(n) {
        None => assert!((1..=154).contains(&n)),
        Some((q, lost, side)) => {
            assert_eq!(side, Ordering::Less);
            if n <= 0 {
                assert_eq!(q.into_limbs(), limbs);
                assert_eq!(lost, tail);
            } else {
                assert!(n >= 155);
                assert_eq!(q.into_limbs(), [0; 8]);
                assert_eq!(lost, tail || limbs != [0; 8]);
            }
        }
    }
}

mod wide;
