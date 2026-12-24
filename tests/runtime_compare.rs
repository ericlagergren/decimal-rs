//! Order after scaling, including cases where only one expansion fits.
use core::cmp::Ordering;

use decimal::{Compact64, Scaled96, Scaled128, Scaled256};

#[test]
fn compare_against_wide() {
    macro_rules! check {
        ($t:ty, $new:expr, $bits:literal) => {{
            type T = $t;
            let new = $new;
            let min = i128::MIN >> (128 - $bits);
            for x in [min, -10, -1, 0, 1, 10, !min] {
                for y in [min, -10, -1, 0, 1, 10, !min] {
                    for (s, t) in [
                        (2, 2),
                        (1, 2),
                        (0, 38),
                        (0, 39),
                        (T::MIN_SCALE, T::MAX_SCALE),
                    ] {
                        let a: T = new(x, s);
                        let b: T = new(y, t);
                        let want = Scaled256::from_i128(x, s).cmp(&Scaled256::from_i128(y, t));
                        assert_eq!(a.cmp(&b), want);
                        assert_eq!(b.cmp(&a), want.reverse());
                        assert_eq!(a == b, want == Ordering::Equal);
                    }
                }
            }
        }};
    }
    check!(Compact64, |c, s| Compact64::new(c, s).unwrap(), 56);
    check!(Scaled96, |c, s| Scaled96::new(c, s).unwrap(), 96);
    check!(Scaled128, Scaled128::new, 128);
}
