//! Ranges, bounds and moments of the random distributions.
#![cfg(test)]

use numkit::{
    Bid32, Bid64, Bid256, DecimalInterchange, Dpd128, Fixed32, Fixed64, Fixed96, Fixed128,
    Fixed256, Numeric,
};
use rand::{
    Rng, RngExt,
    distr::{Distribution, StandardUniform, Uniform, uniform::SampleUniform},
};

/// The library is tested without the generators in `rand`.
struct SplitMix(u64);

impl rand::TryRng for SplitMix {
    type Error = core::convert::Infallible;

    fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
        self.try_next_u64().map(|n| (n >> 32) as u32)
    }

    fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        Ok(z ^ (z >> 31))
    }

    fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
        for chunk in dst.chunks_mut(8) {
            let word = self.try_next_u64()?.to_le_bytes();
            chunk.iter_mut().zip(word).for_each(|(dst, b)| *dst = b);
        }
        Ok(())
    }
}

#[test]
fn unit_interval() {
    fn check<T: DecimalInterchange + ToString>()
    where
        StandardUniform: Distribution<T>,
    {
        let mut rng = SplitMix(1);
        let n = 20_000;
        let mut buckets = [0u32; 10];
        for _ in 0..n {
            let x: T = rng.random();
            assert!(x >= T::ZERO && x < T::ONE);
            assert_eq!(x.exponent(), -(T::DIGITS as i64));
            buckets[(x.to_string().parse::<f64>().unwrap() * 10.0) as usize] += 1;
        }
        // Nine degrees of freedom, far beyond the 1 - 1e-6 quantile of 47.
        let mean = f64::from(n) / 10.0;
        let chi: f64 = buckets
            .iter()
            .map(|&k| (f64::from(k) - mean).powi(2) / mean)
            .sum();
        assert!(chi < 60.0, "{chi} {buckets:?}");
    }
    check::<Bid32>();
    check::<Bid64>();
    check::<Dpd128>();
    check::<Bid256>();
}

/// A small range has every value at nearly equal rates.
fn small<T: SampleUniform + Ord + Copy>(values: [T; 5]) {
    let [low, .., high] = values;
    let mut rng = SplitMix(2);
    let mut counts = [0; 5];
    for _ in 0..10_000 {
        let x = rng.random_range(low..=high);
        counts[values.iter().position(|&v| v == x).unwrap()] += 1;
        assert!(rng.random_range(low..high) < high);
    }
    assert!(
        counts.iter().all(|n| (1800..2200).contains(n)),
        "{counts:?}"
    );
    assert!(rng.random_range(low..=low) == low);
    assert!(Uniform::new(low, low).is_err());
    assert!(Uniform::new_inclusive(high, low).is_err());
}

/// The full range has the largest span that the sampler can hold.
fn full<T: SampleUniform + Ord + Copy>(min: T, zero: T, max: T) {
    let mut rng = SplitMix(3);
    let range = Uniform::new_inclusive(min, max).unwrap();
    let negative = (0..10_000)
        .filter(|_| range.sample(&mut rng) < zero)
        .count();
    assert!((4700..5300).contains(&negative), "{negative}");
}

#[test]
fn ranges() {
    small([-2, -1, 0, 1, 2].map(Fixed32::<2>::from_raw));
    small([-2, -1, 0, 1, 2].map(Fixed64::<2>::from_raw));
    small([-2, -1, 0, 1, 2].map(|n| Fixed96::<2>::from_raw(n).unwrap()));
    small([-2, -1, 0, 1, 2].map(Fixed128::<2>::from_raw));
    small([-2, -1, 0, 1, 2].map(Fixed256::<2>::from_i128));
    small([-2, -1, 0, 1, 2].map(|n| Numeric::<1, 0>::from_i128(n).unwrap()));
    full(Fixed32::<2>::MIN, Fixed32::ZERO, Fixed32::MAX);
    full(Fixed64::<2>::MIN, Fixed64::ZERO, Fixed64::MAX);
    full(Fixed96::<2>::MIN, Fixed96::ZERO, Fixed96::MAX);
    full(Fixed128::<2>::MIN, Fixed128::ZERO, Fixed128::MAX);
    full(Fixed256::<2>::MIN, Fixed256::ZERO, Fixed256::MAX);
    full(Numeric::<76, 2>::MIN, Numeric::ZERO, Numeric::MAX);
}

/// Only the words that the span needs come from the generator.
#[test]
fn draws() {
    struct Count(SplitMix, usize);
    impl rand::TryRng for Count {
        type Error = core::convert::Infallible;
        fn try_next_u32(&mut self) -> Result<u32, Self::Error> {
            self.0.try_next_u32()
        }
        fn try_next_u64(&mut self) -> Result<u64, Self::Error> {
            self.1 += 1;
            self.0.try_next_u64()
        }
        fn try_fill_bytes(&mut self, dst: &mut [u8]) -> Result<(), Self::Error> {
            self.0.try_fill_bytes(dst)
        }
    }
    fn words(sample: impl Fn(&mut Count)) -> usize {
        let mut rng = Count(SplitMix(4), 0);
        sample(&mut rng);
        rng.1
    }
    let x = Fixed256::<0>::from_i128(5);
    assert_eq!(words(|r| assert!(r.random_range(x..=x) == x)), 0);
    let full = Fixed256::<0>::MIN..=Fixed256::MAX;
    assert_eq!(words(|r| assert!(r.random_range(full.clone()) != x)), 4);
    let full = Fixed64::<0>::MIN..=Fixed64::MAX;
    assert_eq!(
        words(|r| assert!(full.contains(&r.random_range(full.clone())))),
        1
    );
    fn is_rng<R: Rng>(_: &R) {}
    is_rng(&SplitMix(0));
}
