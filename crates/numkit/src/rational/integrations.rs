//! Iterator reductions for unbounded ratios and a common Serde wire format.

/// Exact reductions that consume the first term or clone it once.
#[cfg(feature = "alloc")]
mod iter {
    use core::{
        iter::{Product, Sum},
        ops::{Add, Mul},
    };

    use crate::Rational;

    impl Sum for Rational {
        fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
            iter.reduce(Add::add).unwrap_or(Self::ZERO)
        }
    }

    impl Product for Rational {
        fn product<I: Iterator<Item = Self>>(iter: I) -> Self {
            iter.reduce(Mul::mul).unwrap_or(Self::ONE)
        }
    }

    impl<'a> Sum<&'a Rational> for Rational {
        fn sum<I: Iterator<Item = &'a Rational>>(mut iter: I) -> Self {
            let first = iter.next().cloned().unwrap_or(Self::ZERO);
            iter.fold(first, Add::add)
        }
    }

    impl<'a> Product<&'a Rational> for Rational {
        fn product<I: Iterator<Item = &'a Rational>>(mut iter: I) -> Self {
            let first = iter.next().cloned().unwrap_or(Self::ONE);
            iter.fold(first, Mul::mul)
        }
    }
}

/// Width-independent canonical byte strings for non-text serializers.
#[cfg(feature = "serde")]
mod binary {
    #[cfg(feature = "alloc")]
    use alloc::vec::Vec;

    use serde::Serializer;

    #[cfg(feature = "alloc")]
    use crate::{BigInt, BigUint, Rational};
    use crate::{
        ConversionError, Rational32, Rational64, Rational128, Rational256,
        rational::{Parts, Wide, four, gcd},
        serialization::Binary,
    };

    /// The sign belongs to the numerator. It must be clear at zero.
    const SIGN: u8 = 0x80;
    /// Sentinel for a numerator length given by the following eight bytes.
    const LONG: u8 = 0x7f;

    /// Split a canonical byte string before allocating any big integers.
    /// Components are unsigned, minimal and big endian. Zero has no digits.
    fn split(bytes: &[u8]) -> Result<(bool, &[u8], &[u8]), ConversionError> {
        let (&header, rest) = bytes.split_first().ok_or(ConversionError::Invalid)?;
        let neg = header & SIGN != 0;
        let short = header & !SIGN;
        let (len, rest) = if short == LONG {
            let (size, tail) = rest
                .split_first_chunk::<8>()
                .ok_or(ConversionError::Invalid)?;
            let len =
                usize::try_from(u64::from_be_bytes(*size)).map_err(|_| ConversionError::Range)?;
            if len < usize::from(LONG) {
                return Err(ConversionError::Invalid);
            }
            (len, tail)
        } else {
            (usize::from(short), rest)
        };
        let (n, d) = rest.split_at_checked(len).ok_or(ConversionError::Invalid)?;
        if n.first() == Some(&0)
            || d.is_empty()
            || d.first() == Some(&0)
            || n.is_empty() && (neg || d != [1])
        {
            return Err(ConversionError::Invalid);
        }
        Ok((neg, n, d))
    }

    /// Bounded components always fit the short header and a 65-byte buffer.
    fn write<S: Serializer>(x: Parts, s: S) -> Result<S::Ok, S::Error> {
        let n = ruint::aliases::U256::from_limbs(four(x.n)).to_be_bytes::<32>();
        let d = ruint::aliases::U256::from_limbs(four(x.d)).to_be_bytes::<32>();
        let nlen = x.n.bit_len().div_ceil(8);
        let dlen = x.d.bit_len().div_ceil(8);
        let header = nlen as u8 | if x.neg { SIGN } else { 0 };
        let mut out = [0; 65];
        let src = core::iter::once(header)
            .chain(n.into_iter().skip(32 - nlen))
            .chain(d.into_iter().skip(32 - dlen));
        for (dst, byte) in out.iter_mut().zip(src) {
            *dst = byte;
        }
        let bytes = out
            .get(..1 + nlen + dlen)
            .ok_or_else(|| serde::ser::Error::custom(ConversionError::Range))?;
        s.serialize_bytes(bytes)
    }

    /// Check the reduced form before calling the destination's range check.
    fn read(bytes: &[u8]) -> Result<Parts, ConversionError> {
        let (neg, n, d) = split(bytes)?;
        if n.len() > 32 || d.len() > 32 {
            return Err(ConversionError::Range);
        }
        let n = Wide::try_from_be_slice(n).ok_or(ConversionError::Range)?;
        let d = Wide::try_from_be_slice(d).ok_or(ConversionError::Range)?;
        if gcd(n, d) != Wide::ONE {
            return Err(ConversionError::Invalid);
        }
        Ok(Parts { neg, n, d })
    }

    /// All bounded widths share the same codec.
    macro_rules! bounded {
        ($($ty:ident),+) => {$(
            impl Binary for $ty {
                fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
                    write(self.parts(), s)
                }

                fn read(bytes: &[u8]) -> Result<Self, ConversionError> {
                    Self::fit(read(bytes)?)
                }
            }
        )+};
    }

    bounded!(Rational32, Rational64, Rational128, Rational256);

    #[cfg(feature = "alloc")]
    impl Binary for Rational {
        fn write<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
            let (sign, n) = self.numerator().to_bytes_be();
            let n: &[u8] = if sign == num_bigint::Sign::NoSign {
                &[]
            } else {
                n.as_slice()
            };
            let d = self.denominator().to_bytes_be();
            let sign = if sign == num_bigint::Sign::Minus {
                SIGN
            } else {
                0
            };
            let mut out = Vec::with_capacity(9 + n.len() + d.len());
            if n.len() < usize::from(LONG) {
                out.push(sign | n.len() as u8);
            } else {
                out.push(sign | LONG);
                out.extend_from_slice(&(n.len() as u64).to_be_bytes());
            }
            out.extend_from_slice(n);
            out.extend_from_slice(&d);
            s.serialize_bytes(&out)
        }

        fn read(bytes: &[u8]) -> Result<Self, ConversionError> {
            let (neg, n, d) = split(bytes)?;
            let n = BigInt::from(BigUint::from_bytes_be(n));
            let value = Self::from_ratio(if neg { -n } else { n }, BigUint::from_bytes_be(d))?;
            // Reduction changes the denominator exactly when the inputs have
            // a common factor. Reuse the constructor's GCD calculation.
            if value.denominator().to_bytes_be() != d {
                return Err(ConversionError::Invalid);
            }
            Ok(value)
        }
    }
}
