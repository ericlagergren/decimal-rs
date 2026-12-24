//! Exact integer conversions and formatting for bounded numbers.

use core::fmt;

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Kind, Numeric, Scaled96,
    Scaled128, Scaled256, fixed::rescaled, interchange::Decoded, limbs, literal,
};

impl crate::bounded::Value {
    /// Narrow a wide signed magnitude only after removing the scale.
    const fn integer_magnitude(self) -> Result<u128, ConversionError> {
        if let [a, b, c, d, 0, 0, 0, 0] = self.m.into_limbs()
            && let Ok(m) = rescaled(self.neg, [a, b, c, d], -self.e, None)
        {
            let [a, b, c, d] = m;
            return if c | d == 0 {
                Ok(limbs::pair([a, b]))
            } else {
                Err(ConversionError::Range)
            };
        }
        self.scaled(0, None)
    }
}

impl Decoded {
    /// Reject fractions before narrowing to a primitive integer. A
    /// magnitude of 2^127 is allowed when the signed result is negative.
    const fn integer_magnitude(self) -> Result<u128, ConversionError> {
        if !matches!(self.kind, Kind::Finite) {
            return Err(ConversionError::NonFinite);
        }
        match rescaled(self.neg, limbs::unpair(self.coeff), -self.exp, None) {
            Ok(m) => Ok(limbs::pair::<2>(m)),
            Err(e) => Err(e),
        }
    }
}

/// Signed and unsigned inputs use different magnitude extraction so
/// both u128::MAX and i128::MIN can be transported exactly.
macro_rules! integer {
    ($ty:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $int:ty, $sign:ident) => {
        impl$(<$(const $s: i16),+>)? TryFrom<$int> for $ty$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            type Error = ConversionError;

            fn try_from(n: $int) -> Result<Self, Self::Error> {
                Self::from_integer(integer!(@input $sign, n))
            }
        }

        integer!(@out $ty$(<$($s),+>)? $(where $prec)?, $int, $sign);
    };
    (@out $ty:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $int:ty, $sign:ident) => {
        impl$(<$(const $s: i16),+>)? TryFrom<$ty$(<$($s),+>)?> for $int $(where (): crate::NumericPrecision<$prec>)? {
            type Error = ConversionError;

            fn try_from(x: $ty$(<$($s),+>)?) -> Result<Self, Self::Error> {
                let v = x.fields();
                let m = v.integer_magnitude()?;
                integer!(@output $sign, v, m)
            }
        }

        impl$(<$(const $s: i16),+>)? TryFrom<&$ty$(<$($s),+>)?> for $int $(where (): crate::NumericPrecision<$prec>)? {
            type Error = ConversionError;

            fn try_from(x: &$ty$(<$($s),+>)?) -> Result<Self, Self::Error> {
                Self::try_from(*x)
            }
        }
    };
    (@input signed, $n:ident) => { Decoded::finite($n < 0, $n.unsigned_abs() as u128, 0) };
    (@input unsigned, $n:ident) => { Decoded::finite(false, $n as u128, 0) };
    (@output signed, $v:ident, $m:ident) => {
        Self::try_from(crate::fixed::signed($m, $v.neg)?).map_err(|_| ConversionError::Range)
    };
    (@output unsigned, $v:ident, $m:ident) => {{
        if $v.neg && $m != 0 {
            return Err(ConversionError::Range);
        }
        Self::try_from($m).map_err(|_| ConversionError::Range)
    }};
}

/// The 96-bit coefficient holds every machine word at scale zero.
macro_rules! lossless {
    ($($int:ty, $sign:ident);+) => {
        $(
            impl From<$int> for DotNetDecimal {
                fn from(n: $int) -> Self {
                    let x = integer!(@input $sign, n);
                    Self::integer(x.neg, x.coeff as u64)
                }
            }

            integer!(@out DotNetDecimal, $int, $sign);
        )+
    };
}

/// Instantiate the conversions at all Rust integer widths.
macro_rules! primitives {
    ($ty:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $family:ident) => {
        impl$(<$(const $s: i16),+>)? $ty$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Convert a signed magnitude at exponent zero without rounding.
            const fn from_integer(n: Decoded) -> Result<Self, ConversionError> {
                primitives!(@convert $family, n)
            }
        }

        primitives!(@integers $ty$(<$($s),+>)? $(where $prec)?);

        impl$(<$(const $s: i16),+>)? fmt::LowerExp for $ty$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                primitives!(@scientific $ty, self.fields(), f, 'e')
            }
        }

        impl$(<$(const $s: i16),+>)? fmt::UpperExp for $ty$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                primitives!(@scientific $ty, self.fields(), f, 'E')
            }
        }
    };
    (@integers DotNetDecimal) => {
        lossless!(
            i8, signed; i16, signed; i32, signed; i64, signed; isize, signed;
            u8, unsigned; u16, unsigned; u32, unsigned; u64, unsigned; usize, unsigned
        );
        integer!(DotNetDecimal, i128, signed);
        integer!(DotNetDecimal, u128, unsigned);
    };
    (@integers $ty:ident $(<$($s:ident),+>)? $(where $prec:ident)?) => {
        integer!($ty$(<$($s),+>)? $(where $prec)?, i8, signed);
        integer!($ty$(<$($s),+>)? $(where $prec)?, i16, signed);
        integer!($ty$(<$($s),+>)? $(where $prec)?, i32, signed);
        integer!($ty$(<$($s),+>)? $(where $prec)?, i64, signed);
        integer!($ty$(<$($s),+>)? $(where $prec)?, i128, signed);
        integer!($ty$(<$($s),+>)? $(where $prec)?, isize, signed);
        integer!($ty$(<$($s),+>)? $(where $prec)?, u8, unsigned);
        integer!($ty$(<$($s),+>)? $(where $prec)?, u16, unsigned);
        integer!($ty$(<$($s),+>)? $(where $prec)?, u32, unsigned);
        integer!($ty$(<$($s),+>)? $(where $prec)?, u64, unsigned);
        integer!($ty$(<$($s),+>)? $(where $prec)?, u128, unsigned);
        integer!($ty$(<$($s),+>)? $(where $prec)?, usize, unsigned);
    };
    (@scientific Bid256, $v:expr, $f:ident, $e:literal) => { $v.display($f,Some($e)) };
    (@scientific Dpd256, $v:expr, $f:ident, $e:literal) => { $v.display($f,Some($e)) };
    (@scientific Scaled256, $v:expr, $f:ident, $e:literal) => {
        literal::scientific_finite($v, $f, $e)
    };
    (@scientific Numeric, $v:expr, $f:ident, $e:literal) => {
        literal::scientific_finite($v, $f, $e)
    };
    (@scientific Fixed256, $v:expr, $f:ident, $e:literal) => {
        literal::scientific_finite($v, $f, $e)
    };
    (@scientific $ty:ident, $v:expr, $f:ident, $e:literal) => {
        literal::scientific($v, $f, $e)
    };
    (@convert ieee, $n:ident) => { Self::exact($n) };
    (@convert fixed, $n:ident) => { Self::fit($n.wide(), None) };
}

primitives!(Bid32, ieee);
primitives!(Bid64, ieee);
primitives!(Bid96, ieee);
primitives!(Bid128, ieee);
primitives!(Bid256, ieee);
primitives!(Dpd32, ieee);
primitives!(Dpd64, ieee);
primitives!(Dpd96, ieee);
primitives!(Dpd128, ieee);
primitives!(Dpd256, ieee);
primitives!(Fixed32<S>, fixed);
primitives!(Scaled96, fixed);
primitives!(Scaled128, fixed);
primitives!(Compact64, fixed);
primitives!(Scaled256, fixed);
primitives!(Fixed64<S>, fixed);
primitives!(Fixed96<S>, fixed);
primitives!(Fixed128<S>, fixed);
primitives!(Fixed256<S>, fixed);
primitives!(Numeric<P,S> where P, fixed);
primitives!(DotNetDecimal, fixed);
