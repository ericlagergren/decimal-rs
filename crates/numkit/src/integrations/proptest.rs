//! Strategies that shrink toward zero.

use ::proptest::{
    arbitrary::{Arbitrary, Mapped, any},
    strategy::Strategy,
};

use super::sample::{Sample, Seed, numeric_types};
#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128,
    Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, NumericPrecision, Scaled96,
    Scaled128, Scaled256,
};

/// The fields of a [`Seed`] in order. Shrinking starts at the first.
type Fields = (u8, u8, u8, bool, u32, [u64; 4]);

/// Convert the raw choices.
fn build<T: Sample>((class, pattern, digits, neg, exponent, words): Fields) -> T {
    T::sample(Seed {
        class,
        pattern,
        digits,
        neg,
        exponent,
        words,
    })
}

/// Implement the trait for one type.
macro_rules! arbitrary {
    ([$(, $($param:tt)+)?] $t:ty $(where $prec:ident)?) => {
        impl$(<$($param)+>)? Arbitrary for $t $(where (): NumericPrecision<$prec>)? {
            type Parameters = ();
            type Strategy = Mapped<Fields, Self>;

            fn arbitrary_with((): ()) -> Self::Strategy {
                any::<Fields>().prop_map(build)
            }
        }
    };
}

numeric_types!(arbitrary);
