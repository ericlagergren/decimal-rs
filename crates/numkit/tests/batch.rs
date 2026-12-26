//! Scalar equivalence and the prefix contract for parallel slices.
use numkit::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Rounding,
    Scaled96, Scaled128, Scaled256, Status, batch::BatchError,
};

const MODES: [Rounding; 10] = [
    Rounding::HalfEven,
    Rounding::HalfUp,
    Rounding::HalfDown,
    Rounding::HalfCeiling,
    Rounding::HalfFloor,
    Rounding::Up,
    Rounding::Down,
    Rounding::Floor,
    Rounding::Ceiling,
    Rounding::ZeroFiveUp,
];

#[test]
fn every_failure_position_and_shape() {
    type T = Fixed32<0>;
    let one = T::from_raw(1);
    let sentinel = T::from_raw(-73);
    for n in [0, 1, 2, 3, 7, 8, 9, 31, 32, 33, 129] {
        let a = vec![one; n];
        let mut out = vec![sentinel; n];
        T::batch_add(&a, &a, &mut out).unwrap();
        assert_eq!(out, vec![T::from_raw(2); n]);
        for k in 0..n {
            let mut b = a.clone();
            b[k..].fill(T::ZERO);
            out.fill(sentinel);
            assert_eq!(
                T::batch_div(&a, &b, &mut out, Rounding::HalfEven),
                Err(BatchError::Row {
                    index: k,
                    error: ConversionError::DivisionByZero
                })
            );
            assert_eq!(out[..k], a[..k]);
            assert!(out[k..].iter().all(|x| *x == sentinel));
        }
    }
    let a = [one; 2];
    let mut out = [sentinel; 2];
    for (x, y, z) in [
        (&a[..1], &a[..], &a[..]),
        (&a[..], &a[..1], &a[..]),
        (&a[..], &a[..], &a[..1]),
    ] {
        assert_eq!(
            T::batch_mul_add(x, y, z, &mut out, Rounding::Down),
            Err(BatchError::Length)
        );
        assert_eq!(out, [sentinel; 2]);
    }
    assert_eq!(T::batch_add(&a, &a, &mut out[..1]), Err(BatchError::Length));
    assert_eq!(out, [sentinel; 2]);
    assert_eq!(
        T::batch_add(&a, &[one, T::MAX], &mut out),
        Err(BatchError::Row {
            index: 1,
            error: ConversionError::Range
        })
    );
    assert_eq!(out, [T::from_raw(2), sentinel]);
}

#[test]
fn fixed_scales_and_fused_cancellation() {
    macro_rules! check {
        ($t:ty) => {{
            type T = $t;
            let a = ["1.25", "-2.75", "0.05"].map(|s| T::parse_exact(s).unwrap());
            let b = ["0.50", "0.50", "0.30"].map(|s| T::parse_exact(s).unwrap());
            let mut out = a;
            let mut ct = a;
            T::batch_sub(&a, &b, &mut out).unwrap();
            for i in 0..3 {
                assert_eq!(out[i], a[i].checked_sub(b[i]).unwrap());
            }
            for mode in MODES {
                T::batch_mul(&a, &b, &mut out, mode).unwrap();
                T::const_batch_mul(&a, &b, &mut ct, mode).unwrap();
                assert_eq!(out, ct);
                T::batch_div(&a, &b, &mut out, mode).unwrap();
                T::const_batch_div(&a, &b, &mut ct, mode).unwrap();
                assert_eq!(out, ct);
                T::batch_mul_add(&a, &b, &a, &mut out, mode).unwrap();
                T::const_batch_mul_add(&a, &b, &a, &mut ct, mode).unwrap();
                assert_eq!(out, ct);
                for i in 0..3 {
                    assert_eq!(out[i], a[i].checked_mul_add(b[i], a[i], mode).unwrap());
                }
            }
        }};
    }
    check!(Fixed32<2>);
    check!(Fixed64<2>);
    check!(Fixed96<2>);
    check!(Fixed128<2>);
    check!(Fixed256<2>);
    check!(Numeric<8,2>);
    check!(Numeric<76,2>);
    check!(Scaled96);
    check!(Scaled128);
    check!(Scaled256);
    check!(Compact64);
    check!(DotNetDecimal);
    type T = Fixed32<0>;
    let mut out = [T::ZERO];
    T::batch_mul_add(
        &[T::MAX],
        &[T::from_raw(2)],
        &[T::MIN],
        &mut out,
        Rounding::HalfEven,
    )
    .unwrap();
    assert_eq!(out[0].raw(), i32::MAX - 1);
}

#[test]
fn mixed_scales_round_once() {
    type A = Fixed64<3>;
    type B = Fixed64<0>;
    type C = Fixed64<2>;
    const A1: [A; 3] = [A::from_raw(1255), A::from_raw(-1255), A::from_raw(15)];
    const B1: [B; 3] = [B::from_raw(3); 3];
    const PRODUCT: [C; 3] = {
        let mut out = [C::ZERO; 3];
        assert!(A::const_batch_mul_to(&A1, &B1, &mut out, Rounding::HalfEven).is_ok());
        out
    };
    assert_eq!(PRODUCT.map(C::raw), [376, -376, 4]);
    for mode in MODES {
        let mut out = [C::ZERO; 3];
        A::batch_mul_to(&A1, &B1, &mut out, mode).unwrap();
        assert_eq!(out, A1.map(|a| a.checked_mul_to(B1[0], mode).unwrap()));
        A::batch_div_to(&A1, &B1, &mut out, mode).unwrap();
        assert_eq!(out, A1.map(|a| a.checked_div_to(B1[0], mode).unwrap()));
        A::batch_rescale(&A1, &mut out, mode).unwrap();
        assert_eq!(out, A1.map(|a| a.checked_rescale(mode).unwrap()));
    }
    let mut out = [Numeric::<3, -1>::ZERO; 2];
    Numeric::<3, 0>::batch_rescale(
        &[
            Numeric::from_i128(15).unwrap(),
            Numeric::from_i128(-25).unwrap(),
        ],
        &mut out,
        Rounding::HalfEven,
    )
    .unwrap();
    assert_eq!(out.map(|x| x.to_string()), ["20", "-20"]);
}

#[test]
fn ieee_keeps_each_status_and_does_not_stop_on_exceptions() {
    macro_rules! check {
        ($t:ty) => {{
            type T = $t;
            let a = [T::ONE, T::ZERO, T::ONE, T::ONE];
            let b = [T::ZERO, T::ZERO, T::parse_exact("3").unwrap(), T::ONE];
            for mode in MODES {
                let mut out = [(T::ZERO, Status::EMPTY); 4];
                let mut ct = out;
                T::batch_div_round(&a, &b, &mut out, mode).unwrap();
                T::const_batch_div_round(&a, &b, &mut ct, mode).unwrap();
                for i in 0..4 {
                    let (value, status) = a[i].div_round(b[i], mode);
                    for (x, flags) in [out[i], ct[i]] {
                        assert_eq!(x.to_bits(), value.to_bits());
                        assert_eq!(flags, status);
                    }
                }
                assert!(out[0].1.contains(Status::DIVISION_BY_ZERO));
                assert!(out[1].0.is_nan());
                assert!(out[2].1.contains(Status::INEXACT));
                assert!(out[3].1.is_empty());
            }
        }};
    }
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
}
