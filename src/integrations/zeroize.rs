//! Clearing a fixed-width value overwrites it with the zero of its type. For
//! the IEEE types this is 0E+0, whose biased exponent is not zero, so some
//! bytes are not zero either. They are the same whatever the value was.
//! A `BigUint` gives no access to its buffer, so `Decimal` has no
//! implementation.

use ::zeroize::{DefaultIsZeroes, Zeroize};

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Bits96, Compact64, DotNetDecimal, Dpd, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric,
    NumericPrecision, Scaled96, Scaled128, Scaled256,
};

/// The default of each numeric type is zero.
macro_rules! default {
    ($($t:ty),+) => {
        $(impl DefaultIsZeroes for $t {})+
    };
}

default!(Bid32, Bid64, Bid96, Bid128, Bid256);
default!(Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Bits96);
default!(Scaled96, Scaled128, Scaled256, Compact64, DotNetDecimal);

impl<const S: i16> DefaultIsZeroes for Fixed32<S> {}
impl<const S: i16> DefaultIsZeroes for Fixed64<S> {}
impl<const S: i16> DefaultIsZeroes for Fixed96<S> {}
impl<const S: i16> DefaultIsZeroes for Fixed128<S> {}
impl<const S: i16> DefaultIsZeroes for Fixed256<S> {}
impl<const P: i16, const S: i16> DefaultIsZeroes for Numeric<P, S> where (): NumericPrecision<P> {}

impl<T: Zeroize> Zeroize for Dpd<T> {
    fn zeroize(&mut self) {
        self.0.zeroize();
    }
}
