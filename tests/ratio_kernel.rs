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
