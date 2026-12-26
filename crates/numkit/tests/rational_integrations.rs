//! Exact iterator reductions and rational serialization across widths.
#![cfg(test)]

#[cfg(feature = "alloc")]
#[test]
fn reductions() -> Result<(), numkit::ConversionError> {
    use numkit::{BigInt, BigUint, Rational as R};

    assert_eq!(core::iter::empty::<R>().sum::<R>(), R::ZERO);
    assert_eq!(core::iter::empty::<&R>().product::<R>(), R::ONE);
    assert_eq!(core::iter::empty::<&R>().sum::<R>(), R::ZERO);
    assert_eq!(core::iter::empty::<R>().product::<R>(), R::ONE);

    let third = R::new(1, 3)?;
    let large = R::from_ratio(BigInt::from(1) << 1024usize, BigUint::from(3u8))?;
    let terms = [large.clone(), third.clone(), -large.clone()];
    assert_eq!(terms.iter().sum::<R>(), third);
    assert_eq!(terms.into_iter().sum::<R>(), third);
    let factors = [large.clone(), -third.clone(), large.checked_recip()?];
    assert_eq!(factors.iter().product::<R>(), -third.clone());
    assert_eq!(factors.into_iter().product::<R>(), -third);
    Ok(())
}

#[cfg(feature = "serde")]
mod wire {
    use core::fmt::Debug;

    use numkit::{ConversionError, Fixed256, Rational32, Rational64, Rational128, Rational256};
    use serde::{Serialize, de::DeserializeOwned};

    fn check<T: Serialize + DeserializeOwned + ToString + PartialEq + Debug>(x: T) {
        let text = serde_json::to_string(&x).unwrap();
        assert_eq!(text, format!("{:?}", x.to_string()));
        assert_eq!(serde_json::from_str::<T>(&text).unwrap(), x);
        let bytes = postcard::to_allocvec(&x).unwrap();
        assert_eq!(postcard::from_bytes::<T>(&bytes).unwrap(), x);
        let mut cbor = Vec::new();
        ciborium::into_writer(&x, &mut cbor).unwrap();
        assert_eq!(cbor[0] >> 5, 2);
        assert_eq!(ciborium::from_reader::<T, _>(cbor.as_slice()).unwrap(), x);
    }

    #[test]
    fn bounded() -> Result<(), ConversionError> {
        check(Rational32::ZERO);
        check(Rational32::new(i32::MIN, u32::MAX)?);
        check(Rational64::new(i64::MIN, u64::MAX)?);
        check(Rational128::new(i128::MIN, u128::MAX)?);
        check(Rational256::new(Fixed256::MIN, [u64::MAX; 4])?);
        check(Rational256::new(Fixed256::MAX, [u64::MAX; 4])?);
        Ok(())
    }

    #[test]
    fn canonical_text() {
        let x: Rational32 = serde_json::from_str(r#""-10/15""#).unwrap();
        assert_eq!(serde_json::to_string(&x).unwrap(), r#""-2/3""#);
        let y: Rational32 = serde_json::from_str(r#""+10/2""#).unwrap();
        assert_eq!(serde_json::to_string(&y).unwrap(), r#""5""#);
        for bad in [r#""1/0""#, r#""1/-3""#, r#""2147483648""#, "0.5"] {
            assert!(serde_json::from_str::<Rational32>(bad).is_err());
        }
    }

    #[test]
    fn binary_layout() -> Result<(), ConversionError> {
        // Postcard prepends the length of the byte string.
        assert_eq!(postcard::to_allocvec(&Rational32::ZERO).unwrap(), [2, 0, 1]);
        assert_eq!(
            postcard::to_allocvec(&Rational32::ONE).unwrap(),
            [3, 1, 1, 1]
        );
        let bytes = [5, 0x82, 1, 0, 1, 1];
        let x = Rational32::new(-256, 257)?;
        assert_eq!(postcard::to_allocvec(&x).unwrap(), bytes);
        assert_eq!(
            postcard::from_bytes::<Rational256>(&bytes).unwrap(),
            x.widen()
        );
        let large = Rational64::from_integer(i64::from(i32::MAX) + 1);
        let bytes = postcard::to_allocvec(&large).unwrap();
        assert!(postcard::from_bytes::<Rational32>(&bytes).is_err());
        assert_eq!(
            postcard::from_bytes::<Rational128>(&bytes).unwrap().widen(),
            large.widen()
        );
        Ok(())
    }

    #[test]
    fn reject_noncanonical() {
        for raw in [
            [].as_slice(),
            &[0],                                  // missing denominator
            &[0, 2],                               // unreduced zero
            &[0x80, 1],                            // negative zero
            &[1, 0, 1],                            // redundant zero
            &[2, 0, 3, 4],                         // numerator padding
            &[1, 2, 0, 3],                         // denominator padding
            &[1, 2, 0],                            // zero denominator
            &[1, 2, 4],                            // not reduced
            &[3, 1, 2],                            // truncated numerator
            &[0x7f],                               // truncated long header
            &[0x7f, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2], // excessive header
            &[0xff; 10],                           // claimed length exceeds input
        ] {
            let mut bytes = vec![raw.len() as u8];
            bytes.extend_from_slice(raw);
            assert!(
                postcard::from_bytes::<Rational256>(&bytes).is_err(),
                "{raw:?}"
            );
            #[cfg(feature = "alloc")]
            assert!(
                postcard::from_bytes::<numkit::Rational>(&bytes).is_err(),
                "{raw:?}"
            );
        }
    }

    #[cfg(feature = "alloc")]
    #[test]
    fn arbitrary() -> Result<(), ConversionError> {
        use numkit::{BigInt, BigUint, Rational};

        check(Rational::ZERO);
        let x = Rational::new(-2, 3)?;
        let bytes = postcard::to_allocvec(&x).unwrap();
        assert_eq!(
            bytes,
            postcard::to_allocvec(&Rational32::new(-2, 3)?).unwrap()
        );
        assert_eq!(postcard::from_bytes::<Rational>(&bytes).unwrap(), x);
        for nbytes in [33, 126, 127, 128, 1024] {
            let n = -(BigInt::from(1) << (8usize * (nbytes - 1usize)));
            let d = (BigUint::from(1u8) << 2048usize) + 1u8;
            let x = Rational::from_ratio(n, d)?;
            let bytes = postcard::to_allocvec(&x).unwrap();
            assert!(postcard::from_bytes::<Rational256>(&bytes).is_err());
            // Payloads between 128 and 16383 bytes have a two-byte length.
            if nbytes >= 127 {
                assert_eq!(bytes[2], 0xff);
                assert_eq!(bytes[3..11], (nbytes as u64).to_be_bytes());
            } else {
                assert_eq!(bytes[2], 0x80 | nbytes as u8);
            }
            check(x);
        }
        Ok(())
    }
}
