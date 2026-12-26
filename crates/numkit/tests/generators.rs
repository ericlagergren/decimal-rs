//! Generated values are valid, reach the difficult cases and shrink to zero.
#![cfg(test)]

#[cfg(feature = "arbitrary")]
mod fuzzing {
    use arbitrary::{Arbitrary, Unstructured};
    use numkit::{
        Bid32, Bid64, Bid128, Compact64, DecimalInterchange, DotNetDecimal, Dpd64, Dpd256, Fixed32,
        Fixed256, Numeric, Scaled96, Scaled256,
    };

    /// Draw many values from a SplitMix64 stream.
    fn draw<T: for<'a> Arbitrary<'a>>() -> Vec<T> {
        let mut state = 0u64;
        let bytes: Vec<u8> = (0..200_000)
            .flat_map(|_| {
                state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
                let z = (state ^ (state >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                (z ^ (z >> 31)).to_le_bytes()
            })
            .collect();
        let mut u = Unstructured::new(&bytes);
        let (size, max) = T::size_hint(0);
        assert_eq!(max, Some(size));
        let mut values = Vec::new();
        while u.len() >= size {
            let before = u.len();
            values.push(T::arbitrary(&mut u).unwrap());
            assert_eq!(before - u.len(), size, "size_hint is exact");
        }
        values
    }

    fn ieee<T: for<'a> Arbitrary<'a> + DecimalInterchange>() {
        let values = draw::<T>();
        type Test<T> = (&'static str, fn(&T) -> bool);
        let tests: [Test<T>; 13] = [
            ("zero", |x| x.is_zero()),
            ("negative zero", |x| x.is_zero() && x.is_sign_negative()),
            ("nonzero quantum", |x| x.is_zero() && x.exponent() != 0),
            ("quiet", |x| x.is_nan() && !x.is_signaling()),
            ("signaling", |x| x.is_signaling()),
            ("diagnostic", |x| x.is_nan() && x.precision() > 1),
            ("infinity", |x| x.is_infinite()),
            ("subnormal", |x| x.is_subnormal()),
            ("largest exponent", |x| {
                x.is_finite() && x.adjusted() == T::EMAX
            }),
            ("redundant bits", |x| !x.is_canonical()),
            ("full precision", |x| {
                x.is_finite() && x.precision() == T::DIGITS
            }),
            ("integer", |x| x.is_integer() && !x.is_zero()),
            ("fraction", |x| x.is_finite() && !x.is_integer()),
        ];
        for (name, test) in tests {
            assert!(values.iter().any(test), "{name}");
        }
    }

    #[test]
    fn interchange_classes() {
        ieee::<Bid32>();
        ieee::<Dpd64>();
        ieee::<Bid128>();
        ieee::<Dpd256>();
    }

    #[test]
    fn midpoints() {
        // One digit beyond the precision of decimal32 decides the rounding.
        let ties = draw::<Bid64>()
            .iter()
            .filter(|x| {
                let s = format!("{x:e}").replace(['-', '.'], "");
                let digits = s.split('e').next().unwrap_or_default();
                digits.trim_end_matches('0').len() == 1 && digits.starts_with('5')
            })
            .count();
        assert!(ties > 100, "{ties}");
    }

    #[test]
    fn fixed_ranges() {
        let x = draw::<Fixed32<2>>();
        assert!(x.contains(&Fixed32::MIN) && x.contains(&Fixed32::MAX));
        let x = draw::<Fixed256<2>>();
        assert!(x.contains(&Fixed256::MIN) && x.contains(&Fixed256::MAX));
        let x = draw::<Numeric<5, 2>>();
        assert!(x.contains(&Numeric::MIN) && x.contains(&Numeric::MAX));
        assert!(x.iter().all(|x| Numeric::<5, 2>::from_raw(x.raw()).is_ok()));
        let x = draw::<DotNetDecimal>();
        assert!(
            x.iter()
                .all(|x| DotNetDecimal::from_bits(x.to_bits()).is_ok())
        );
        for scale in 0..=28 {
            assert!(x.iter().any(|x| x.scale() == scale));
        }
        for x in [
            draw::<Scaled96>()
                .iter()
                .map(|x| x.scale())
                .collect::<Vec<_>>(),
            draw::<Scaled256>().iter().map(|x| x.scale()).collect(),
        ] {
            assert!(x.iter().filter(|s| s.unsigned_abs() <= 40).count() > x.len() / 2);
            assert!(x.iter().any(|&s| s > 1 << 30) && x.iter().any(|&s| s < -(1 << 30)));
        }
        assert!(draw::<Compact64>().iter().any(|x| x.scale() == -128));
    }

    #[test]
    fn exhausted_input() {
        let mut u = Unstructured::new(&[]);
        assert!(Bid64::arbitrary(&mut u).unwrap().to_bits() == Bid64::ZERO.to_bits());
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn arbitrary_precision() {
        use numkit::Decimal;

        let x = draw::<Decimal>();
        assert!(x.iter().any(|x| x.is_infinite()));
        assert!(x.iter().any(|x| x.is_signaling()));
        assert!(
            x.iter()
                .any(|x| x.is_nan() && x.payload() != Some(0u8.into()))
        );
        assert!(x.iter().any(|x| x.is_zero() && x.is_sign_negative()));
        assert!(x.iter().any(|x| x.precision() == 78));
        assert!(x.iter().all(|x| x.exponent().abs() <= 6200));
        for x in x {
            let y: Decimal = x.to_string().parse().unwrap();
            assert!(y.total_cmp(&x).is_eq());
        }
    }
}

#[cfg(feature = "proptest")]
mod properties {
    use numkit::{Bid64, Bid256, DotNetDecimal, Dpd128, Fixed64, Numeric, Rounding, Scaled128};
    use proptest::{
        arbitrary::any,
        prop_assert, prop_assert_eq, proptest,
        strategy::Strategy,
        test_runner::{Config, TestError, TestRunner},
    };

    proptest! {
        #[test]
        fn addition_commutes(x: Bid64, y: Bid64) {
            let (z, w) = (x + y, y + x);
            prop_assert!(z == w || z.is_nan() && w.is_nan());
        }

        #[test]
        fn text_round_trips(a: Dpd128, b: Bid256, c: Scaled128, d: DotNetDecimal) {
            // Text drops redundant encodings, but nothing else.
            let y: Dpd128 = a.to_string().parse().unwrap();
            prop_assert!(y.total_cmp(&a).is_eq());
            let y: Bid256 = b.to_string().parse().unwrap();
            prop_assert!(y.total_cmp(&b).is_eq());
            let y: Scaled128 = c.to_string().parse().unwrap();
            prop_assert_eq!((y.coefficient(), y.scale()), (c.coefficient(), c.scale()));
            let y: DotNetDecimal = d.to_string().parse().unwrap();
            prop_assert_eq!(y.to_bits(), d.to_bits());
        }

        #[test]
        fn fixed_products(x: Fixed64<4>, y: Numeric<18, 4>) {
            if let Ok(z) = x.checked_mul(x, Rounding::Floor) {
                prop_assert!(z >= Fixed64::ZERO);
            }
            prop_assert!(Numeric::MIN <= y && y <= Numeric::MAX);
        }
    }

    /// A property that fails for all large values shrinks to a small one.
    #[test]
    fn shrinks() {
        let mut runner = TestRunner::new(Config {
            failure_persistence: None,
            ..Config::default()
        });
        let limit = Bid64::try_from(1000).unwrap();
        let strategy = any::<Bid64>().prop_filter("finite", |x| x.is_finite());
        let Err(TestError::Fail(_, x)) = runner.run(&strategy, |x| {
            prop_assert!(x < limit);
            Ok(())
        }) else {
            panic!("the property must fail");
        };
        assert!(x < Bid64::try_from(20_000).unwrap(), "{x}");
    }
}
