//! Selection and comparison agree with their branching counterparts.

use core::fmt::Debug;

use ctutils::{Choice, CtAssign, CtAssignSlice, CtEq, CtEqSlice, CtGt, CtLt, CtSelect};
use decimal::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Bits96, Compact64, DotNetDecimal, Dpd, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
};

fn select<T: CtAssignSlice + CtSelect + PartialEq + Debug + Copy>(a: T, b: T) {
    assert_ne!(a, b);
    assert_eq!(a.ct_select(&b, Choice::FALSE), a);
    assert_eq!(a.ct_select(&b, Choice::TRUE), b);
    let mut x = [a, b];
    x.ct_assign(&[b, a], Choice::FALSE);
    assert_eq!(x, [a, b]);
    x.ct_assign(&[b, a], Choice::TRUE);
    assert_eq!(x, [b, a]);
}

/// Values must be in ascending order.
fn compare<T: CtAssignSlice + CtSelect + CtEqSlice + CtGt + CtLt + Ord + Debug + Copy>(
    values: &[T],
) {
    assert!(values.is_sorted());
    for a in values {
        for b in values {
            assert_eq!(a.ct_eq(b).to_bool(), a == b, "{a:?} {b:?}");
            assert_eq!(a.ct_gt(b).to_bool(), a > b, "{a:?} {b:?}");
            assert_eq!(a.ct_lt(b).to_bool(), a < b, "{a:?} {b:?}");
        }
    }
    assert!(values.ct_eq(values).to_bool());
    select(values[0], values[1]);
}

#[test]
fn ordered_types() {
    compare(&[i32::MIN, -1, 0, 1, i32::MAX].map(Fixed32::<2>::from_raw));
    compare(&[i64::MIN, -1, 0, 1, i64::MAX].map(Fixed64::<2>::from_raw));
    compare(&[i128::MIN, -1, 0, 1, i128::MAX].map(Fixed128::<2>::from_raw));
    let x = [-(1 << 95), -(1 << 64), -1, 0, 1, 1 << 32, (1 << 95) - 1];
    compare(&x.map(|n| Fixed96::<2>::from_raw(n).unwrap()));
    let high = Fixed256::<2>::from_raw([0, 0, 1, 0]);
    let low = Fixed256::from_raw([0, 0, u64::MAX, u64::MAX]);
    let x = [-1, 0, 1, i128::MAX].map(Fixed256::from_i128);
    compare(&[
        Fixed256::MIN,
        low,
        x[0],
        x[1],
        x[2],
        x[3],
        high,
        Fixed256::MAX,
    ]);
}

#[test]
fn numeric_widths() {
    macro_rules! check {
        ($($p:literal),+) => {
            $(
                let [a, b, c] = [-1, 0, 1].map(|n| Numeric::<$p, 0>::from_i128(n).unwrap());
                compare(&[Numeric::<$p, 0>::MIN, a, b, c, Numeric::MAX]);
            )+
        };
    }
    check!(1, 2, 3, 9, 18, 19, 38, 39, 76);
}

#[test]
fn selected_types() {
    select(Bid32::ONE, Bid32::MIN);
    select(Bid64::ONE, Bid64::MIN);
    select(Bid96::ONE, Bid96::MIN);
    select(Bid128::ONE, Bid128::MIN);
    select(Bid256::ONE, Bid256::MIN);
    select(Dpd32::ONE, Dpd32::MIN);
    select(Dpd64::ONE, Dpd64::MIN);
    select(Dpd96::ONE, Dpd96::MIN);
    select(Dpd128::ONE, Dpd128::MIN);
    select(Dpd256::ONE, Dpd256::MIN);
    select(Scaled96::ZERO, Scaled96::MIN);
    select(Scaled128::ZERO, Scaled128::MIN);
    select(Scaled256::ZERO, Scaled256::MIN);
    select(Compact64::ZERO, Compact64::MIN);
    select(DotNetDecimal::ONE, DotNetDecimal::MIN);
}

/// Raw words compare by bits, as their `==` does.
#[test]
fn raw_words() {
    fn check<T: CtAssignSlice + CtSelect + CtEqSlice + PartialEq + Debug + Copy>(a: T, b: T) {
        select(a, b);
        assert!(a.ct_eq(&a).to_bool() && !a.ct_eq(&b).to_bool());
    }
    check(Dpd(Dpd32::ONE.to_bits()), Dpd(Dpd32::MIN.to_bits()));
    check(Dpd(Dpd64::ONE.to_bits()), Dpd(Dpd64::MIN.to_bits()));
    check(Dpd(Dpd96::ONE.to_bits()), Dpd(Dpd96::MIN.to_bits()));
    check(Dpd(Dpd128::ONE.to_bits()), Dpd(Dpd128::MIN.to_bits()));
    check(Dpd(Dpd256::ONE.to_bits()), Dpd(Dpd256::MIN.to_bits()));
    check(Bits96::default(), Bid96::ONE.to_bits());
}
