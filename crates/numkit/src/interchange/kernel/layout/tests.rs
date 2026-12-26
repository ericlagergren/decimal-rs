use ruint::Uint;

use super::{K32, K64, K96, K128, K256, Layout};

/// An independent integer type that holds every product below.
type Wide = Uint<1088, 17>;

fn whole(low: &[u64], high: &[u64]) -> Wide {
    let mut z = [0; 17];
    z[..low.len()].copy_from_slice(low);
    z[low.len()..][..high.len()].copy_from_slice(high);
    Wide::from_limbs(z)
}

/// The factor is the reciprocal of d for quotients below x, as in `sound` of
/// `proofs/limb_cuts.rs`.
fn assert_sound(d: Wide, factor: &[u64], shift: u32, x: Wide, limbs: usize) {
    let (w, s) = (Wide::ONE << (64 * limbs), Wide::ONE << shift);
    assert!(s < d && d < s * Wide::from(2));
    assert_eq!(whole(factor, &[]), w * s / d);
    assert!(x > Wide::ZERO && Wide::from(2) * x * d <= w * (d - s));
}

/// The statements that `proofs/limb_layouts.rs` takes for granted.
fn assert_entries<T: Layout<N>, const N: usize>(p: usize, first: usize, len: usize) {
    let ten = |k: usize| Wide::from(10).pow(Wide::from(k));
    let (x, w) = (ten(p), Wide::ONE << (64 * N));
    assert_eq!(
        (T::TEN.len(), T::CUT.len(), T::FIRST, T::FAR.len()),
        (len, p + 3, first, 2 * p - first)
    );
    for (k, (low, high)) in T::TEN.iter().enumerate() {
        assert_eq!(whole(low, high), ten(k));
    }
    for (k, t) in T::CUT.iter().enumerate().skip(1) {
        assert_eq!(whole(&t.divisor, &[]), ten(k));
        assert!(t.shift < 64 * N as u32 && Wide::from(2) * ten(k) <= w);
        assert_sound(ten(k), &t.factor, t.shift, x, N);
    }
    for (k, t) in T::FAR.iter().enumerate() {
        let d = ten(first + k);
        assert!(t.shift < 128 * N as u32 && Wide::from(2) * d <= w * w);
        assert_sound(d, &t.factor, t.shift, x, N);
    }
    assert_eq!(whole(&T::LIMIT, &[]), ten(T::P));
    assert_eq!(whole(&T::DECADE, &[]), ten(T::P - 1));
}

#[test]
fn entries_are_sound() {
    assert_entries::<K32, 1>(16, 7, 39);
    assert_entries::<K64, 1>(16, 7, 39);
    assert_entries::<K96, 2>(34, 25, 78);
    assert_entries::<K128, 2>(34, 25, 78);
    assert_entries::<K256, 4>(70, 70, 155);
}
