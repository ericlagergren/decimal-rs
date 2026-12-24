//! Clearing leaves the default, which is zero for every type.

use core::fmt::Debug;

use decimal::{
    Bid32, Bid128, Bid256, Bits96, Compact64, DotNetDecimal, Dpd, Dpd96, Dpd256, Fixed96, Fixed256,
    Numeric, Scaled96, Scaled256,
};
use zeroize::Zeroize;

fn clear<T: Zeroize + Default + PartialEq + Debug + Copy>(x: T) {
    assert_ne!(x, T::default());
    let mut one = x;
    one.zeroize();
    assert_eq!(one, T::default());
    let mut all = [x; 3];
    all.zeroize();
    assert_eq!(all, [T::default(); 3]);
}

#[test]
fn fixed_width() {
    clear(Bid32::ONE);
    clear(Bid128::MIN);
    clear(Bid256::MAX);
    clear(Dpd96::INFINITY);
    clear(Dpd256::ONE);
    clear(Fixed96::<2>::MIN);
    clear(Fixed256::<2>::MAX);
    clear(Numeric::<19, 2>::MIN);
    clear(Scaled96::MAX);
    clear(Scaled256::MIN);
    clear(Compact64::MIN);
    clear(DotNetDecimal::MIN);
    let mut raw = Dpd(Dpd96::ONE.to_bits());
    raw.zeroize();
    assert_eq!(raw, Dpd(Bits96::default()));
}

/// The documented constant, which is not all zeros for an IEEE type.
#[test]
fn ieee_bits() {
    let mut x = Bid32::MAX;
    x.zeroize();
    assert_eq!(x.to_bits(), Bid32::ZERO.to_bits());
    assert_ne!(x.to_bits(), 0);
    let mut slice = [Dpd96::MIN, Dpd96::NAN];
    slice.as_mut_slice().zeroize();
    assert_eq!(slice.map(Dpd96::to_bits), [Dpd96::ZERO.to_bits(); 2]);
}
