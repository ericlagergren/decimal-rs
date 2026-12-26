//! Read the reduced components without exposing storage choices.

use core::{array, iter, slice};

use num_bigint::{Sign, U64Digits};

use super::{BigInt, BigUint, Coeff, Rational, Repr};

/// Little-endian magnitude words. Zero has no significant words.
enum Limbs<'a> {
    /// At most two words from an inline integer.
    Inline(iter::Take<array::IntoIter<u64, 2>>),
    /// Significant prefix of a fixed-size block.
    Block(slice::Iter<'a, u64>),
    /// Platform-independent digits, including on 32-bit targets.
    Big(U64Digits<'a>),
}

impl<'a> Limbs<'a> {
    /// Avoid borrowing a temporary or allocating for a machine integer.
    fn inline(x: u128) -> Self {
        let count = (128 - x.leading_zeros()).div_ceil(64) as usize;
        Self::Inline([x as u64, (x >> 64) as u64].into_iter().take(count))
    }

    /// Skip padding at the most significant end.
    fn block(mut words: &'a [u64]) -> Self {
        while let Some((0, rest)) = words.split_last() {
            words = rest;
        }
        Self::Block(words.iter())
    }

    /// Borrow a promoted component directly from its owning integer.
    fn coefficient(x: &'a Coeff) -> Self {
        match x {
            Coeff::Small(n) => Self::inline(*n),
            Coeff::Large(n) => Self::Big(n.iter_u64_digits()),
        }
    }
}

impl Iterator for Limbs<'_> {
    type Item = u64;

    fn next(&mut self) -> Option<u64> {
        match self {
            Self::Inline(it) => it.next(),
            Self::Block(it) => it.next().copied(),
            Self::Big(it) => it.next(),
        }
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        match self {
            Self::Inline(it) => it.size_hint(),
            Self::Block(it) => it.size_hint(),
            Self::Big(it) => it.size_hint(),
        }
    }
}

impl ExactSizeIterator for Limbs<'_> {}

impl DoubleEndedIterator for Limbs<'_> {
    fn next_back(&mut self) -> Option<u64> {
        match self {
            Self::Inline(it) => it.next_back(),
            Self::Block(it) => it.next_back().copied(),
            Self::Big(it) => it.next_back(),
        }
    }
}

impl Rational {
    /// Whether the numerator is negative. Canonical zero is nonnegative.
    pub const fn is_sign_negative(&self) -> bool {
        self.negative()
    }

    /// Iterate over the absolute numerator in base 2⁶⁴, least significant
    /// word first, without allocation. Zero yields an empty iterator.
    ///
    /// ```
    /// use decimal::Rational;
    ///
    /// let x = Rational::new(-((1i128 << 64) + 5), 11)?;
    /// assert!(x.is_sign_negative());
    /// assert!(x.numerator_limbs().eq([5, 1]));
    /// assert!(x.denominator_limbs().eq([11]));
    /// # Ok::<(), decimal::ConversionError>(())
    /// ```
    pub fn numerator_limbs(&self) -> impl DoubleEndedIterator<Item = u64> + ExactSizeIterator + '_ {
        match &self.0 {
            Repr::Native(_, n, _) => Limbs::inline(*n),
            Repr::Double(_, n, _) => Limbs::block(n),
            Repr::Input(_, x) => Limbs::block(&x.n),
            Repr::Block(_, x) => Limbs::block(&x.n),
            Repr::General(p) => Limbs::coefficient(&p.n),
        }
    }

    /// Iterate over the positive denominator in base 2⁶⁴, least significant
    /// word first, without allocation or high zero padding.
    pub fn denominator_limbs(
        &self,
    ) -> impl DoubleEndedIterator<Item = u64> + ExactSizeIterator + '_ {
        match &self.0 {
            Repr::Native(_, _, d) => Limbs::inline(*d),
            Repr::Double(_, _, d) => Limbs::block(d),
            Repr::Input(_, x) => Limbs::block(&x.d),
            Repr::Block(_, x) => Limbs::block(&x.d),
            Repr::General(p) => Limbs::coefficient(&p.d),
        }
    }

    /// Consume this ratio and return its reduced numerator and denominator.
    /// Reuses owned big-integer buffers when available. For allocation-free
    /// access use [`Self::numerator_limbs`] and [`Self::denominator_limbs`].
    pub fn into_parts(self) -> (BigInt, BigUint) {
        fn take(x: Coeff) -> BigUint {
            match x {
                Coeff::Small(n) => n.into(),
                Coeff::Large(n) => n,
            }
        }
        if let Repr::General(p) = self.0 {
            let sign = if p.neg { Sign::Minus } else { Sign::Plus };
            (BigInt::from_biguint(sign, take(p.n)), take(p.d))
        } else {
            (self.numerator(), self.denominator())
        }
    }
}
