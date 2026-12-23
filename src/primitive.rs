//! Exact integer conversions and formatting for bounded numbers.

use core::fmt;

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Kind, Numeric, Scaled96,
    Scaled128, Scaled256, interchange::Decoded, literal,
};

impl crate::bounded::Value {
    /// Narrow a wide signed magnitude only after removing the scale.
    const fn integer_magnitude(self) -> Result<u128, ConversionError> {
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
        self.wide().scaled(0, None)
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

/// Instantiate the conversions at all Rust integer widths.
macro_rules! primitives {
    ($ty:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $family:ident) => {
        impl$(<$(const $s: i16),+>)? $ty$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Convert a signed magnitude at exponent zero without rounding.
            const fn from_integer(n: Decoded) -> Result<Self, ConversionError> {
                primitives!(@convert $family, n)
            }
        }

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

/// num-traits identities require infallible Add and Mul. Fixed-point
/// scale can preclude even representing one, so expose bounds there.
#[cfg(feature = "num-traits")]
mod traits {
    use num_traits::{Bounded, MulAdd, One, Zero};

    use super::{
        Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128,
        Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96, Scaled128,
        Scaled256,
    };
    #[cfg(feature = "alloc")]
    use crate::Decimal;

    /// Supply identities for generic floating-point algorithms.
    macro_rules! floating {
        ($t:ty) => {
            impl Zero for $t {
                fn zero() -> Self {
                    Self::ZERO
                }

                fn is_zero(&self) -> bool {
                    crate::DecimalClassify::is_zero(self)
                }
            }

            impl One for $t {
                fn one() -> Self {
                    Self::ONE
                }
            }
        };
    }

    /// Word formats also have finite bounds.
    macro_rules! ieee {
        ($t:ty) => {
            floating!($t);
            impl MulAdd for $t {
                type Output = Self;
                fn mul_add(self, b: Self, c: Self) -> Self {
                    self.mul_add(b, c)
                }
            }

            impl Bounded for $t {
                fn min_value() -> Self {
                    Self::MIN
                }

                fn max_value() -> Self {
                    Self::MAX
                }
            }
        };
    }

    ieee!(Bid32);
    ieee!(Bid64);
    ieee!(Bid96);
    ieee!(Bid128);
    ieee!(Bid256);
    ieee!(Dpd32);
    ieee!(Dpd64);
    ieee!(Dpd96);
    ieee!(Dpd128);
    ieee!(Dpd256);

    #[cfg(feature = "alloc")]
    floating!(Decimal);

    #[cfg(feature = "alloc")]
    impl MulAdd for Decimal {
        type Output = Self;
        fn mul_add(self, b: Self, c: Self) -> Self {
            let mut ctx = crate::Context::UNLIMITED;
            ctx.fma(&self, &b, &c)
        }
    }

    /// All finite formats have a largest positive and negative value.
    macro_rules! bounds {
        ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?) => {
            impl$(<$(const $s: i16),+>)? Bounded for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
                fn min_value() -> Self {
                    Self::MIN
                }

                fn max_value() -> Self {
                    Self::MAX
                }
            }
        };
    }

    bounds!(Fixed32<S>);
    bounds!(Fixed64<S>);
    bounds!(Fixed96<S>);
    bounds!(Fixed128<S>);
    bounds!(Fixed256<S>);
    bounds!(Numeric<P,S> where P);
    bounds!(Scaled96);
    bounds!(Scaled128);
    bounds!(Compact64);
    bounds!(Scaled256);
    bounds!(DotNetDecimal);
}
