//! Const evaluation and bit-for-bit differential tests of values and conditions.
use numkit::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Rounding, Status,
};

macro_rules! check {
    ($t:ty) => {{
        type T = $t;
        const ONE: T = T::ONE;
        const TWO: T = ONE.const_add(ONE);
        const THREE: T = TWO.const_mul_add(TWO, ONE.with_sign(true));
        const Q: (T, Status) = ONE.const_div_round(THREE, Rounding::HalfEven);
        const R: T = THREE.const_rem(TWO);
        const NEG: T = ONE.const_sub(TWO);
        const _: () = {
            assert!(Q.1.contains(Status::INEXACT));
            assert!(NEG.is_sign_negative());
            assert!(ONE.const_mul(T::ZERO).is_zero());
            assert!(ONE.const_div(T::ZERO).is_infinite());
        };
        assert_eq!(R.to_bits(), ONE.to_bits());
        let xs = [
            T::MIN,
            T::MAX,
            ONE,
            TWO,
            THREE,
            NEG,
            T::ZERO,
            T::ZERO.with_sign(true),
            T::NAN,
            T::SNAN.with_sign(true),
            T::INFINITY,
            T::NEG_INFINITY,
            T::MIN_POSITIVE,
            T::MIN_POSITIVE_SUBNORMAL,
            Q.0,
            "-1.2500".parse::<T>()?,
        ];
        let same = |a: (T, Status), b: (T, Status)| {
            assert_eq!((a.0.to_bits(), a.1), (b.0.to_bits(), b.1), "{a:?} {b:?}");
        };
        let mode = Rounding::HalfEven;
        for &x in &xs {
            for &y in &xs {
                assert_eq!((x + y).to_bits(), x.add_round(y, mode).0.to_bits());
                assert_eq!((x - y).to_bits(), x.sub_round(y, mode).0.to_bits());
                assert_eq!((x * y).to_bits(), x.mul_round(y, mode).0.to_bits());
                assert_eq!((x / y).to_bits(), x.div_round(y, mode).0.to_bits());
            }
        }
        for mode in [
            Rounding::HalfEven,
            Rounding::HalfUp,
            Rounding::HalfDown,
            Rounding::HalfCeiling,
            Rounding::HalfFloor,
            Rounding::Floor,
            Rounding::Ceiling,
            Rounding::Up,
            Rounding::Down,
            Rounding::ZeroFiveUp,
        ] {
            for (i, &x) in xs.iter().enumerate() {
                for (j, &y) in xs.iter().enumerate() {
                    let z = xs[(i + j) % xs.len()];
                    same(x.const_add_round(y, mode), x.add_round(y, mode));
                    same(x.const_sub_round(y, mode), x.sub_round(y, mode));
                    same(x.const_mul_round(y, mode), x.mul_round(y, mode));
                    same(
                        x.const_mul_add_round(y, z, mode),
                        x.mul_add_round(y, z, mode),
                    );
                    same(x.const_div_round(y, mode), x.div_round(y, mode));
                    same(x.const_rem_round(y, mode), x.rem_round(y, mode));
                }
            }
        }
    }};
}

#[test]
fn both_encodings() -> Result<(), numkit::ParseError> {
    check!(Bid32);
    check!(Bid64);
    check!(Bid96);
    check!(Bid128);
    check!(Bid256);
    check!(Dpd32);
    check!(Dpd64);
    check!(Dpd96);
    check!(Dpd128);
    check!(Dpd256);
    Ok(())
}
