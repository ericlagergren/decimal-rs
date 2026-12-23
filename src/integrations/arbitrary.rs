//! Fuzzer input. An exhausted input continues with zeros.

use ::arbitrary::{Arbitrary, Result, Unstructured};

use super::sample::{Sample, Seed, numeric_types};
#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128,
    Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, NumericPrecision, Scaled96,
    Scaled128, Scaled256,
};

/// Words that can affect the result.
const fn words<T>() -> usize {
    let n = size_of::<T>().div_ceil(8);
    if n < 4 { n } else { 4 }
}

/// Read only as many words as the type can use.
fn read<T: Sample>(u: &mut Unstructured<'_>) -> Result<T> {
    let mut seed = Seed {
        class: u.arbitrary()?,
        pattern: u.arbitrary()?,
        digits: u.arbitrary()?,
        neg: u.arbitrary()?,
        exponent: u.arbitrary()?,
        words: [0; 4],
    };
    for word in seed.words.iter_mut().take(words::<T>()) {
        *word = u.arbitrary()?;
    }
    Ok(T::sample(seed))
}

/// Implement the trait for one type.
macro_rules! arbitrary {
    ([$($param:tt)*] $t:ty $(where $prec:ident)?) => {
        impl<'a $($param)*> Arbitrary<'a> for $t $(where (): NumericPrecision<$prec>)? {
            fn arbitrary(u: &mut Unstructured<'a>) -> Result<Self> {
                read(u)
            }

            fn size_hint(_: usize) -> (usize, Option<usize>) {
                let n = 8 + 8 * words::<Self>();
                (n, Some(n))
            }
        }
    };
}

numeric_types!(arbitrary);
