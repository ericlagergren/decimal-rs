//! Exact cancellation against independent trial division.
#[path = "../src/cancel.rs"]
mod kernel;

#[test]
fn reduction() {
    const END: (u128, u128, u128) = kernel::cancel(u128::MAX, u128::MAX / 3);
    assert_eq!(END, (3, 1, u128::MAX / 3));
    assert_eq!(kernel::cancel(0, 0), (0, 0, 0));
    assert_eq!(kernel::cancel(0, 1 << 127), (0, 1, 1 << 127));
    assert_eq!(kernel::cancel(u128::MAX, 0), (1, 0, u128::MAX));
    assert_eq!(kernel::cancel(u128::MAX, 1 << 64), (u128::MAX, 1 << 64, 1));
    for a in 0..128u128 {
        for b in 1..128u128 {
            let (x, y, g) = kernel::cancel(a, b);
            assert_eq!((x * g, y * g), (a, b));
            assert!((2..=y).all(|i| x % i != 0 || y % i != 0));
        }
    }
}

#[test]
fn odd_differences_and_exact_division() {
    const POWER: u128 = kernel::exact(3 << 126, 1 << 126);
    assert_eq!(POWER, 3);
    for shift in 0..128 {
        let p = 1u128 << shift;
        assert_eq!(kernel::exact(0, p), 0);
        for x in [1u128, 3, 27, u64::MAX as u128, (1 << 64) + 1, u128::MAX] {
            let a = x << shift;
            assert_eq!(kernel::exact(a, p), a / p);
            for b in [a, p, a.wrapping_sub(2), a.wrapping_add(2), u128::MAX, 0] {
                let (mut r, mut s) = (a, b);
                while s != 0 {
                    (r, s) = (s, r % s);
                }
                assert_eq!(kernel::gcd(a, b), r);
                assert_eq!(kernel::gcd(b, a), r);
                if let (Some(x), Some(y)) = (a.checked_div(r), b.checked_div(r)) {
                    assert_eq!(kernel::cancel(a, b), (x, y, r));
                }
            }
        }
    }
}
