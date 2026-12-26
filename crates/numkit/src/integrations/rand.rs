//! Uniform random numbers.
//!
//! An IEEE type samples `[0, 1)` from the standard distribution, with one
//! coefficient unit between neighbors, as `f64` does. A fixed scale samples
//! any range without bias. Runtime scales have no canonical grid.

use core::marker::PhantomData;

use ::rand::{
    Rng,
    distr::{
        Distribution, StandardUniform,
        uniform::{Error, SampleBorrow, SampleUniform, UniformSampler},
    },
};
use ruint::aliases::U256;

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64,
    Fixed96, Fixed128, Fixed256, Numeric, NumericPrecision,
    bounded::{Value, Wide, ten},
};

/// Sample `0..=max` by rejection. Each attempt succeeds with a probability
/// above one half and draws only the words that `max` occupies.
fn up_to<R: Rng + ?Sized>(rng: &mut R, max: U256) -> U256 {
    let mask = U256::MAX >> (256 - max.bit_len());
    let count = max.bit_len().div_ceil(64);
    loop {
        let mut words = [0; 4];
        words
            .iter_mut()
            .take(count)
            .for_each(|word| *word = rng.next_u64());
        let n = U256::from_limbs(words) & mask;
        if n <= max {
            return n;
        }
    }
}

/// All multiples of the last place below one are equally likely.
macro_rules! unit_interval {
    ($($t:ident),+) => {
        $(
            impl Distribution<$t> for StandardUniform {
                fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> $t {
                    let digits = <$t>::DIGITS;
                    let [a, b, c, d, ..] = (ten(digits) - Wide::ONE).into_limbs();
                    let n = up_to(rng, U256::from_limbs([a, b, c, d]));
                    let v = Value::new(false, Wide::from(n), -(digits as i64));
                    <$t>::exact_finite(v).unwrap_or(<$t>::ZERO)
                }
            }
        )+
    };
}

unit_interval!(
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
);

/// A coefficient as a two's-complement word.
pub trait Raw: Copy + Ord {
    /// Sign-extend the coefficient.
    fn to_word(self) -> U256;

    /// Narrow a word between two coefficients of this type.
    fn from_word(word: U256) -> Self;
}

/// Uniform distribution over the coefficients of a fixed-point range.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct UniformFixed<T> {
    /// Least coefficient.
    low: U256,
    /// Distance to the greatest coefficient.
    span: U256,
    /// Type of the samples.
    marker: PhantomData<T>,
}

impl<T: Raw> UniformFixed<T> {
    /// Both bounds are inclusive and ordered.
    fn between(low: T, high: T) -> Self {
        let low = low.to_word();
        Self {
            low,
            span: high.to_word().wrapping_sub(low),
            marker: PhantomData,
        }
    }

    /// Draw one coefficient.
    fn draw<R: Rng + ?Sized>(&self, rng: &mut R) -> T {
        T::from_word(self.low.wrapping_add(up_to(rng, self.span)))
    }
}

/// Connect a type to the sampler.
macro_rules! range {
    ([$($param:tt)*] $t:ty $(where $prec:ident)?, $to:expr, $from:expr) => {
        impl<$($param)*> Raw for $t $(where (): NumericPrecision<$prec>)? {
            fn to_word(self) -> U256 {
                U256::from_limbs($to(self))
            }

            fn from_word(word: U256) -> Self {
                $from(word.into_limbs())
            }
        }

        impl<$($param)*> SampleUniform for $t $(where (): NumericPrecision<$prec>)? {
            type Sampler = UniformFixed<Self>;
        }

        impl<$($param)*> UniformSampler for UniformFixed<$t> $(where (): NumericPrecision<$prec>)? {
            type X = $t;

            fn new<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
            where
                B1: SampleBorrow<Self::X>,
                B2: SampleBorrow<Self::X>,
            {
                let (low, high) = (*low.borrow(), *high.borrow());
                if low >= high {
                    return Err(Error::EmptyRange);
                }
                let mut range = Self::between(low, high);
                range.span -= U256::ONE;
                Ok(range)
            }

            fn new_inclusive<B1, B2>(low: B1, high: B2) -> Result<Self, Error>
            where
                B1: SampleBorrow<Self::X>,
                B2: SampleBorrow<Self::X>,
            {
                let (low, high) = (*low.borrow(), *high.borrow());
                if low > high {
                    return Err(Error::EmptyRange);
                }
                Ok(Self::between(low, high))
            }

            fn sample<R: Rng + ?Sized>(&self, rng: &mut R) -> Self::X {
                self.draw(rng)
            }
        }
    };
}

/// Widen a primitive coefficient.
const fn extend(n: i128) -> [u64; 4] {
    Fixed256::<0>::from_i128(n).raw()
}

/// Undo [`extend`].
const fn low([a, b, ..]: [u64; 4]) -> i128 {
    ((b as u128) << 64 | a as u128) as i128
}

range!([const S: i16] Fixed32<S>, |x: Self| extend(x.raw().into()), |w| Self::from_raw(low(w) as i32));
range!([const S: i16] Fixed64<S>, |x: Self| extend(x.raw().into()), |w| Self::from_raw(low(w) as i64));
range!([const S: i16] Fixed96<S>, |x: Self| extend(x.raw()), |w| Self::from_raw(low(w)).unwrap_or(Self::ZERO));
range!([const S: i16] Fixed128<S>, |x: Self| extend(x.raw()), |w| Self::from_raw(low(w)));
range!([const S: i16] Fixed256<S>, Self::raw, Self::from_raw);
range!([const P: i16, const S: i16] Numeric<P, S> where P, Self::raw, |w| Self::from_raw(w).unwrap_or(Self::ZERO));
