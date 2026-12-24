//! Shares that add up to the original amount.

#[cfg(feature = "alloc")]
use alloc::{vec, vec::Vec};
use core::{
    iter::FusedIterator,
    num::NonZeroUsize,
    ops::{Add, Shr, Sub},
};

use super::{Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, NumericPrecision};
use crate::{
    ConversionError,
    bounded::{Value, Wide},
};

/// Prevent weights that could disagree between passes.
mod sealed {
    /// Implemented by [`super::AllocationWeight`] types.
    pub trait Sealed {
        /// Coefficient, or `None` below zero.
        fn weight(&self) -> Option<super::Wide>;
    }
}
use sealed::Sealed;

/// A relative weight for [`Fixed64::allocate_into`] and the same method
/// on other types. Implemented by unsigned integers and fixed-point numbers.
pub trait AllocationWeight: Sealed {}

/// Unsigned ratios such as 50, 30 and 20.
macro_rules! integers {
    ($($t:ty),+) => {
        $(
            impl Sealed for $t {
                fn weight(&self) -> Option<Wide> {
                    Some(Wide::from(*self))
                }
            }
            impl AllocationWeight for $t {}
        )+
    };
}
integers!(u8, u16, u32, u64, u128, usize);

/// Largest-remainder method on the floors and remainders from `parts`.
/// `share` receives the position and magnitude of each share.
fn distribute<N, I>(
    amount: N,
    total: N,
    [zero, one]: [N; 2],
    parts: impl Fn() -> I,
    mut share: impl FnMut(usize, N),
) where
    N: Copy + Ord + Add<Output = N> + Sub<Output = N> + Shr<usize, Output = N>,
    I: Iterator<Item = (N, N)>,
{
    // Rounding down leaves fewer units than there are nonzero remainders.
    let mut left = amount - parts().fold(zero, |sum, (q, _)| sum + q);
    if left == zero {
        parts().enumerate().for_each(|(i, (q, _))| share(i, q));
        return;
    }
    let count = |cutoff| {
        parts()
            .filter(|&(_, r)| r >= cutoff)
            .fold(zero, |n, _| n + one)
    };

    // Find the least remainder that receives a unit without storing the
    // remainders. At least `left` of them reach `low` throughout.
    let (mut low, mut high) = (one, total);
    while high - low > one {
        let middle = low + ((high - low) >> 1);
        if count(middle) >= left {
            low = middle;
        } else {
            high = middle;
        }
    }
    // Everything above the cutoff gets a unit. Earlier shares win ties.
    left = left - count(high);
    for (i, (q, r)) in parts().enumerate() {
        let tie = r == low && left != zero;
        if tie {
            left = left - one;
        }
        share(i, if r > low || tie { q + one } else { q });
    }
}

/// Check the weights, then use the narrowest division that holds every
/// product. A product has at most 510 bits.
fn allocate<W: Sealed>(
    amount: Wide,
    weights: &[W],
    mut share: impl FnMut(usize, Wide),
) -> Result<(), ConversionError> {
    let mut total = Wide::ZERO;
    for w in weights {
        total += w.weight().ok_or(ConversionError::Invalid)?;
    }
    if total.is_zero() {
        return Err(ConversionError::DivisionByZero);
    }
    let checked = || weights.iter().map(|w| w.weight().unwrap_or_default());
    if amount.bit_len() + total.bit_len() <= 128 {
        let [amount, total] = [amount, total].map(|x| x.wrapping_to::<u128>());
        let parts = || {
            checked().map(|w| {
                let product = amount * w.wrapping_to::<u128>();
                (product / total, product % total)
            })
        };
        distribute(amount, total, [0, 1], parts, |i, q| share(i, Wide::from(q)));
    } else {
        let parts = || checked().map(|w| (amount * w).div_rem(total));
        distribute(amount, total, [Wide::ZERO, Wide::ONE], parts, share);
    }
    Ok(())
}

/// Iterator over equal shares, returned by [`Fixed64::allocate_evenly`] and
/// the same method on other types.
#[derive(Clone, Debug)]
#[must_use]
pub struct EvenShares<T> {
    /// Share one unit further from zero.
    large: T,
    /// All other shares.
    small: T,
    /// Large shares left.
    extra: usize,
    /// All shares left.
    count: usize,
}

impl<T: Copy> Iterator for EvenShares<T> {
    type Item = T;

    fn next(&mut self) -> Option<T> {
        self.count = self.count.checked_sub(1)?;
        if let Some(extra) = self.extra.checked_sub(1) {
            self.extra = extra;
            Some(self.large)
        } else {
            Some(self.small)
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        (self.count, Some(self.count))
    }
}

impl<T: Copy> ExactSizeIterator for EvenShares<T> {}
impl<T: Copy> FusedIterator for EvenShares<T> {}

/// Attach the shared algorithm to one type.
macro_rules! allocation {
    ($t:ident<$($s:ident),+> $(where $prec:ident)?) => {
        impl<$(const $s: i16),+> Sealed for $t<$($s),+> $(where (): NumericPrecision<$prec>)? {
            fn weight(&self) -> Option<Wide> {
                let x = self.mixed_term();
                (!x.neg).then_some(x.m)
            }
        }
        impl<$(const $s: i16),+> AllocationWeight for $t<$($s),+> $(where (): NumericPrecision<$prec>)? {}

        impl<$(const $s: i16),+> $t<$($s),+> $(where (): NumericPrecision<$prec>)? {
            /// Divide the amount in proportion to the weights. The shares
            /// always add up to the amount.
            ///
            /// Each share is rounded toward zero. The units left over go to
            /// the shares with the largest discarded fractions, and to the
            /// earlier share in a tie. No share is off by a whole unit.
            /// A negative amount gives the negated shares, so a refund
            /// matches its charge.
            ///
            /// ```
            /// use decimal::Fixed64;
            /// type Cents = Fixed64<2>;
            /// // Spread a $5.00 discount over three invoice lines.
            /// let lines: [Cents; 3] = ["19.99".parse()?, "5.01".parse()?, "8.00".parse()?];
            /// let mut shares = [Cents::ZERO; 3];
            /// Cents::from_raw(500).allocate_into(&lines, &mut shares)?;
            /// assert_eq!(shares.map(Cents::raw), [303, 76, 121]);
            /// # Ok::<(), decimal::ConversionError>(())
            /// ```
            ///
            /// The time grows with the number of shares times the number of
            /// bits in the total weight.
            ///
            /// # Errors
            ///
            /// Rejects negative weights, a total weight of zero and slices
            /// of different lengths, leaving `out` unchanged.
            pub fn allocate_into<W: AllocationWeight>(
                self,
                weights: &[W],
                out: &mut [Self],
            ) -> Result<(), ConversionError> {
                if weights.len() != out.len() {
                    return Err(ConversionError::Invalid);
                }
                let x = self.mixed_term();
                allocate(x.m, weights, |i, m| {
                    // A share is never larger than the amount, so it fits.
                    if let (Some(dst), Ok(y)) = (out.get_mut(i), Self::fit(Value { m, ..x }, None)) {
                        *dst = y;
                    }
                })
            }

            /// Collect the shares of [`Self::allocate_into`].
            ///
            /// # Errors
            ///
            /// Rejects negative weights and a total weight of zero.
            #[cfg(feature = "alloc")]
            pub fn allocate<W: AllocationWeight>(
                self,
                weights: &[W],
            ) -> Result<Vec<Self>, ConversionError> {
                let mut out = vec![Self::ZERO; weights.len()];
                self.allocate_into(weights, &mut out)?;
                Ok(out)
            }

            /// Divide the amount into equal shares that add up to it. The
            /// first shares get the extra units.
            ///
            /// ```
            /// use core::num::NonZeroUsize;
            /// use decimal::Fixed64;
            /// let bill: Fixed64<2> = "10.00".parse()?;
            /// let shares = bill.allocate_evenly(NonZeroUsize::MIN.saturating_add(2));
            /// assert!(shares.map(Fixed64::raw).eq([334, 333, 333]));
            /// # Ok::<(), decimal::ConversionError>(())
            /// ```
            pub fn allocate_evenly(self, count: NonZeroUsize) -> EvenShares<Self> {
                let x = self.mixed_term();
                let (q, r) = x.m.div_rem(Wide::from(count.get()));
                // The larger share exists only if it is within the amount.
                let share = |m| Self::fit(Value { m, ..x }, None).unwrap_or(self);
                EvenShares {
                    large: share(if r.is_zero() { q } else { q + Wide::ONE }),
                    small: share(q),
                    extra: r.wrapping_to(),
                    count: count.get(),
                }
            }
        }
    };
}

allocation!(Fixed32<S>);
allocation!(Fixed64<S>);
allocation!(Fixed96<S>);
allocation!(Fixed128<S>);
allocation!(Fixed256<S>);
allocation!(Numeric<P, S> where P);
