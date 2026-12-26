//! Exact changes of rational width. All source pairs are already reduced.

use super::{Rational32, Rational64, Rational128, Rational256};
use crate::ConversionError;

/// Widen native fields directly and reuse the existing four-word widening.
/// Narrow through the same signed and unsigned range checks as arithmetic.
macro_rules! bounded {
    ($small:ty => $($large:ty),*) => {
        $(
            impl From<$small> for $large {
                fn from(x: $small) -> Self {
                    Self {
                        n: x.n.into(),
                        d: x.d.into(),
                    }
                }
            }

            impl TryFrom<$large> for $small {
                type Error = ConversionError;

                fn try_from(x: $large) -> Result<Self, Self::Error> {
                    Self::fit(x.parts())
                }
            }
        )*

        impl From<$small> for Rational256 {
            fn from(x: $small) -> Self {
                x.widen()
            }
        }

        impl TryFrom<Rational256> for $small {
            type Error = ConversionError;

            fn try_from(x: Rational256) -> Result<Self, Self::Error> {
                Self::fit(x.parts())
            }
        }
    };
}

bounded!(Rational32 => Rational64, Rational128);
bounded!(Rational64 => Rational128);
bounded!(Rational128 =>);

/// A bounded source always fits inline. Conversely, canonical storage
/// guarantees that any heap-backed pair exceeds the widest destination.
#[cfg(feature = "alloc")]
mod arbitrary {
    use super::{ConversionError, Rational32, Rational64, Rational128, Rational256};
    use crate::{Rational, rational::four};

    /// Test the borrowed value before copying any components.
    macro_rules! convert {
        ($($ty:ty),+) => {$(
            impl From<$ty> for Rational {
                fn from(x: $ty) -> Self {
                    let p = x.parts();
                    Self::inline(p.neg, four(p.n), four(p.d))
                }
            }

            impl TryFrom<&Rational> for $ty {
                type Error = ConversionError;

                fn try_from(x: &Rational) -> Result<Self, Self::Error> {
                    Self::fit(x.bounded().ok_or(ConversionError::Range)?)
                }
            }

            impl TryFrom<Rational> for $ty {
                type Error = ConversionError;

                fn try_from(x: Rational) -> Result<Self, Self::Error> {
                    Self::try_from(&x)
                }
            }
        )+};
    }

    convert!(Rational32, Rational64, Rational128, Rational256);
}
