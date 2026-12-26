//! Allocation-backed rationals with inline pairs through 256 bits.
mod components;

use alloc::{borrow::Cow, boxed::Box};
use core::{
    cmp::Ordering,
    ops::{Add, AddAssign, Mul, MulAssign, Neg, Sub, SubAssign},
};

use num_bigint::Sign;

use super::{
    karatsuba::multiply,
    magnitude::Coeff::{self, Small},
};
use crate::{
    BigInt, BigUint, ConversionError, cancel,
    operators::{check, operators},
};

/// Canonical finite fraction. Both magnitudes up to 256 bits stay inline.
/// Use checked division to handle a zero divisor without panicking.
///
/// ```
/// use numkit::Rational;
/// let third = Rational::new(1,3)?;
/// let sixth = Rational::new(1,6)?;
/// assert_eq!(&third + &sixth, Rational::new(1,2)?);
/// # Ok::<(), numkit::ConversionError>(())
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
#[must_use]
pub struct Rational(Repr);

/// Choose the smallest pair that fits, including on every non-product
/// construction path. This keeps derived equality and hashing canonical.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Repr {
    /// Both components fit in two words.
    Native(bool, u128, u128),
    /// One or both components need three or four words.
    Double(bool, [u64; 4], [u64; 4]),
    /// Full inputs to a 16-by-16 word product.
    Input(bool, Box<Block<16>>),
    /// A full pair of 31- or 32-word magnitudes shares one allocation.
    Block(bool, Box<Block<32>>),
    /// Other pairs with at least one component wider than four words.
    General(Components),
}

/// Direct destination of the first Karatsuba split. No intermediate
/// conversion through two separate BigUint buffers is necessary.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Block<const N: usize> {
    /// Numerator, zero-extended to the block width.
    n: [u64; N],
    /// Denominator, zero-extended to the block width.
    d: [u64; N],
}

impl<const N: usize> Block<N> {
    /// Pack once when constructing a balanced fraction.
    fn new(n: &BigUint, d: &BigUint) -> Box<Self> {
        Box::new(Self {
            n: super::karatsuba::words(n),
            d: super::karatsuba::words(d),
        })
    }

    /// Materialize general coefficients for non-block operations.
    fn parts(&self, neg: bool) -> Components {
        Components {
            neg,
            n: Coeff::Large(super::karatsuba::pack(&self.n)),
            d: Coeff::Large(super::karatsuba::pack(&self.d)),
        }
    }
}

/// Borrow this pair for unbounded arithmetic or materialize it from inline storage.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Components {
    /// False for zero.
    neg: bool,
    /// Unsigned numerator.
    n: Coeff,
    /// Positive denominator.
    d: Coeff,
}

/// Common factor of magnitudes, at least one nonzero.
fn common(a: &Coeff, b: &Coeff) -> Coeff {
    if let (Small(x), Small(y)) = (a, b) {
        return Small(cancel::gcd(*x, *y));
    }
    if *a == Small(1) || *b == Small(1) {
        return Small(1);
    }
    if let (Coeff::Large(n), Small(k)) | (Small(k), Coeff::Large(n)) = (a, b) {
        if *k == 0 {
            return Coeff::Large(n.clone());
        }
        if k.is_power_of_two() {
            let shift = n
                .trailing_zeros()
                .unwrap_or(0)
                .min(u64::from(k.trailing_zeros()));
            return Small(1u128 << shift);
        }
        if let Ok(word) = u32::try_from(*k) {
            let r = (n % word).iter_u64_digits().next().unwrap_or(0);
            return Small(cancel::gcd(*k, r as u128));
        }
    }
    super::lehmer::gcd(&a.as_big(), &b.as_big()).into()
}

/// Divide by a known non-unit factor. Keep the quotient compact.
fn quotient(x: &Coeff, g: &Coeff) -> Coeff {
    match (x, g) {
        (Small(n), Small(d)) => Small(cancel::exact(*n, *d)),
        (Coeff::Large(n), Small(d)) if d.is_power_of_two() => (n >> d.trailing_zeros()).into(),
        (Coeff::Large(n), Small(d)) if *d <= u64::MAX as u128 && n.bits() >= 512 => {
            super::cofactor::word(n, *d as u64).into()
        }
        _ => crate::coeff::wide::quotient(&x.as_big(), &g.as_big())
            .0
            .into(),
    }
}

/// Reuse an owned coefficient when the inputs were already coprime.
fn reduce(n: Coeff, d: Coeff) -> (Coeff, Coeff) {
    let g = common(&n, &d);
    if g == Small(1) {
        (n, d)
    } else {
        (quotient(&n, &g), quotient(&d, &g))
    }
}

/// Borrow uncancelled components so large inputs can feed the multiplier
/// directly. The caller handles equal magnitudes before computing a GCD.
fn cross<'a>(a: &'a Coeff, b: &'a Coeff) -> (Cow<'a, Coeff>, Cow<'a, Coeff>) {
    let g = common(a, b);
    if g == Small(1) {
        (Cow::Borrowed(a), Cow::Borrowed(b))
    } else {
        (Cow::Owned(quotient(a, &g)), Cow::Owned(quotient(b, &g)))
    }
}

/// Consume an available numerator buffer. Subtraction may demote the result.
fn combine(x: Coeff, y: &Coeff, sub: bool) -> Coeff {
    if let Coeff::Large(mut m) = x {
        match (sub, y) {
            (false, Small(n)) => m += *n,
            (true, Small(n)) => m -= *n,
            (false, Coeff::Large(n)) => m += n,
            (true, Coeff::Large(n)) => m -= n,
        }
        m.into()
    } else if sub {
        x.sub(y)
    } else {
        x.add(y)
    }
}

impl Rational {
    /// Additive identity.
    pub const ZERO: Self = Self::from_integer(0);
    /// Multiplicative identity.
    pub const ONE: Self = Self::from_integer(1);

    /// Embed a machine integer.
    pub const fn from_integer(n: i128) -> Self {
        Self(Repr::Native(n < 0, n.unsigned_abs(), 1))
    }

    /// Construct from machine components without allocation.
    ///
    /// # Errors
    ///
    /// Rejects a zero denominator.
    pub const fn new(n: i128, d: u128) -> Result<Self, ConversionError> {
        if d == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        let (a, b, _) = cancel::cancel(n.unsigned_abs(), d);
        Ok(Self(Repr::Native(n < 0, a, b)))
    }

    /// Reduce an arbitrary numerator and denominator.
    ///
    /// # Errors
    ///
    /// Rejects a zero denominator.
    pub fn from_ratio(n: BigInt, d: BigUint) -> Result<Self, ConversionError> {
        if d == BigUint::ZERO {
            return Err(ConversionError::DivisionByZero);
        }
        let (sign, n) = n.into_parts();
        let (n, d) = reduce(n.into(), d.into());
        Ok(Rational::reduced(sign == Sign::Minus, n, d))
    }

    /// Sign of a nonzero value.
    const fn negative(&self) -> bool {
        match &self.0 {
            Repr::Native(s, ..) | Repr::Double(s, ..) | Repr::Input(s, _) | Repr::Block(s, _) => *s,
            Repr::General(p) => p.neg,
        }
    }

    /// Zero always has native components and denominator one.
    const fn zero(&self) -> bool {
        matches!(self.0, Repr::Native(_, 0, _))
    }

    /// Signed numerator in lowest terms.
    pub fn numerator(&self) -> BigInt {
        let n = self.magnitude();
        BigInt::from_biguint(
            if self.negative() {
                Sign::Minus
            } else {
                Sign::Plus
            },
            n,
        )
    }

    /// Unsigned numerator without constructing a signed temporary.
    fn magnitude(&self) -> BigUint {
        match &self.0 {
            Repr::Native(_, n, _) => (*n).into(),
            Repr::Double(_, n, _) => super::karatsuba::pack(n),
            Repr::Input(_, x) => super::karatsuba::pack(&x.n),
            Repr::Block(_, x) => super::karatsuba::pack(&x.n),
            Repr::General(p) => p.n.big(),
        }
    }

    /// Positive denominator.
    pub fn denominator(&self) -> BigUint {
        match &self.0 {
            Repr::Native(_, _, d) => (*d).into(),
            Repr::Double(_, _, d) => super::karatsuba::pack(d),
            Repr::Input(_, x) => super::karatsuba::pack(&x.d),
            Repr::Block(_, x) => super::karatsuba::pack(&x.d),
            Repr::General(p) => p.d.big(),
        }
    }

    /// Whether the value is an integer.
    pub const fn is_integer(&self) -> bool {
        match &self.0 {
            Repr::Native(_, _, d) => *d == 1,
            Repr::Double(_, _, d) => matches!(d, [1, 0, 0, 0]),
            Repr::Input(..) | Repr::Block(..) => false,
            Repr::General(p) => matches!(p.d, Small(1)),
        }
    }

    /// Store a reduced pair in the smallest inline representation.
    pub(super) const fn inline(neg: bool, n: [u64; 4], d: [u64; 4]) -> Self {
        let [l, h, i, j] = n;
        let [u, v, k, m] = d;
        if i | j | k | m == 0 {
            return Self(Repr::Native(
                neg && (l | h) != 0,
                super::join([l, h]),
                super::join([u, v]),
            ));
        }
        Self(Repr::Double(neg, n, d))
    }

    /// Both components fit in 256 bits except for an optional 257th
    /// numerator bit. Only that final result needs heap storage.
    fn finish128(p: super::Parts, carry: bool) -> Self {
        let [a, b, c, d, ..] = p.n.into_limbs();
        let [e, f, g, h, ..] = p.d.into_limbs();
        if carry {
            return Self::reduced(
                p.neg,
                Coeff::Large(super::karatsuba::pack(&[a, b, c, d, 1])),
                super::karatsuba::pack(&[e, f, g, h]).into(),
            );
        }
        Self::inline(p.neg, [a, b, c, d], [e, f, g, h])
    }

    /// Widen both inline representations without constructing a BigUint.
    pub(super) const fn bounded(&self) -> Option<super::Parts> {
        const fn wide([a, b, c, d]: [u64; 4]) -> super::Wide {
            super::Wide::from_limbs([a, b, c, d, 0, 0, 0, 0])
        }
        match &self.0 {
            Repr::Native(s, a, b) => Some(super::Parts {
                neg: *s,
                n: super::extend(*a),
                d: super::extend(*b),
            }),
            Repr::Double(s, a, b) => Some(super::Parts {
                neg: *s,
                n: wide(*a),
                d: wide(*b),
            }),
            _ => None,
        }
    }

    /// Only final components exceeding the inline pair capacity can allocate.
    fn finish256(p: super::Parts, carry: bool) -> Self {
        let [a, b, c, d, e, f, g, h] = p.n.into_limbs();
        let [i, j, k, l, m, n, o, q] = p.d.into_limbs();
        if !carry && e | f | g | h | m | n | o | q == 0 {
            return Self::inline(p.neg, [a, b, c, d], [i, j, k, l]);
        }
        let num = if carry || e | f | g | h != 0 {
            Coeff::Large(super::karatsuba::pack(&[
                a,
                b,
                c,
                d,
                e,
                f,
                g,
                h,
                carry as u64,
            ]))
        } else {
            unpack([a, b, c, d])
        };
        let den = if m | n | o | q == 0 {
            unpack([i, j, k, l])
        } else {
            Coeff::Large(super::karatsuba::pack(&p.d.into_limbs()))
        };
        Self::reduced(p.neg, num, den)
    }

    /// Accept already-coprime components, clearing negative zero.
    fn reduced(neg: bool, n: Coeff, d: Coeff) -> Self {
        if let (Small(a), Small(b)) = (&n, &d) {
            return Self(Repr::Native(neg && *a != 0, *a, *b));
        }
        let fits = |x: &Coeff| match x {
            Small(_) => true,
            Coeff::Large(v) => v.bits() <= 256,
        };
        if fits(&n) && fits(&d) {
            let words = |x: &Coeff| match x {
                Small(a) => [*a as u64, (*a >> 64) as u64, 0, 0],
                Coeff::Large(v) => super::karatsuba::words(v),
            };
            return Self(Repr::Double(neg, words(&n), words(&d)));
        }
        if let (Coeff::Large(a), Coeff::Large(b)) = (&n, &d) {
            match (a.bits(), b.bits()) {
                (961..=1024, 961..=1024) => return Self(Repr::Input(neg, Block::new(a, b))),
                (1921..=2048, 1921..=2048) => return Self(Repr::Block(neg, Block::new(a, b))),
                _ => {}
            }
        }
        Self(Repr::General(Components { neg, n, d }))
    }

    /// Unbounded operations can borrow promoted components without copying.
    fn parts(&self) -> Cow<'_, Components> {
        match &self.0 {
            Repr::General(p) => Cow::Borrowed(p),
            Repr::Input(s, x) => Cow::Owned(x.parts(*s)),
            Repr::Block(s, x) => Cow::Owned(x.parts(*s)),
            Repr::Native(s, a, b) => Cow::Owned(Components {
                neg: *s,
                n: Small(*a),
                d: Small(*b),
            }),
            Repr::Double(s, a, b) => Cow::Owned(Components {
                neg: *s,
                n: unpack(*a),
                d: unpack(*b),
            }),
        }
    }

    /// Add using a borrowed right operand.
    #[inline]
    fn sum(&self, rhs: &Self, sub: bool) -> Self {
        if let (Repr::Native(s, a, b), Repr::Native(t, c, d)) = (&self.0, &rhs.0)
            && (*a | *b | *c | *d) >> 64 == 0
        {
            let (n, d, flip, carry) =
                super::sum64(*a as u64, *b as u64, *c as u64, *d as u64, s ^ t ^ sub);
            if carry {
                return Self(Repr::Double(
                    *s,
                    [n as u64, (n >> 64) as u64, 1, 0],
                    [d as u64, (d >> 64) as u64, 0, 0],
                ));
            }
            return Self(Repr::Native((*s ^ flip) && n != 0, n, d));
        }
        if let (Repr::Native(s, a, b), Repr::Native(t, c, d)) = (&self.0, &rhs.0) {
            let (sum, carry) = super::Sum::carrying(*s, *a, *b, *c, *d, s ^ t ^ sub);
            return Self::finish128(sum.parts(), carry);
        }
        self.general_sum(rhs, sub)
    }

    /// Borrow both components for unbounded addition.
    #[inline(never)]
    fn general_sum(&self, rhs: &Self, sub: bool) -> Self {
        if let (Some(a), Some(b)) = (self.bounded(), rhs.bounded()) {
            let (sum, carry) = a.carrying_sum(b, sub);
            return Self::finish256(sum, carry);
        }
        self.parts().sum(&rhs.parts(), sub)
    }

    /// Recover the owned left buffer for a common denominator.
    fn assign_sum(&mut self, rhs: &Self, sub: bool) {
        if !matches!(self.0, Repr::General(_)) {
            *self = self.sum(rhs, sub);
            return;
        }
        let r = rhs.parts();
        if let Repr::General(p) = &mut self.0
            && p.d == r.d
        {
            p.accumulate(&r, sub);
            let Components { neg, n, d } = core::mem::replace(
                p,
                Components {
                    neg: false,
                    n: Small(0),
                    d: Small(1),
                },
            );
            *self = Rational::reduced(neg, n, d);
        } else {
            *self = self.parts().sum(&r, sub);
        }
    }
}

/// Restore the coefficient invariant when only one component was wide.
fn unpack([a, b, c, d]: [u64; 4]) -> Coeff {
    if c | d == 0 {
        Small(super::join([a, b]))
    } else {
        Coeff::Large(super::karatsuba::pack(&[a, b, c, d]))
    }
}

impl Components {
    /// Update a numerator in place with a shared denominator.
    fn accumulate(&mut self, rhs: &Self, sub: bool) {
        let x = core::mem::replace(&mut self.n, Small(0));
        let opposite = self.neg != (rhs.neg ^ sub);
        let t = if opposite && x < rhs.n {
            self.neg = !self.neg;
            rhs.n.sub(&x)
        } else {
            combine(x, &rhs.n, opposite)
        };
        let d = core::mem::replace(&mut self.d, Small(1));
        (self.n, self.d) = reduce(t, d);
        self.neg &= self.n != Small(0);
    }

    /// Scale to the least common denominator. Only factors of g can cancel.
    fn sum(&self, rhs: &Self, sub: bool) -> Rational {
        if self.d == rhs.d {
            let mut out = self.clone();
            out.accumulate(rhs, sub);
            return Rational::reduced(out.neg, out.n, out.d);
        }
        let g = common(&self.d, &rhs.d);
        let scaled;
        let (b, d) = if g == Small(1) {
            (&self.d, &rhs.d)
        } else {
            scaled = (quotient(&self.d, &g), quotient(&rhs.d, &g));
            (&scaled.0, &scaled.1)
        };
        let x = multiply(&self.n, d);
        let y = multiply(&rhs.n, b);
        let (neg, t) = if self.neg == (rhs.neg ^ sub) {
            (self.neg, combine(x, &y, false))
        } else if x < y {
            (!self.neg, combine(y, &x, true))
        } else {
            (self.neg, combine(x, &y, true))
        };
        if g == Small(1) {
            return Rational::reduced(neg, t, multiply(b, d));
        }
        let h = common(&t, &g);
        if h == Small(1) {
            return Rational::reduced(neg, t, multiply(b, &rhs.d));
        }
        Rational::reduced(neg, quotient(&t, &h), multiply(b, &quotient(&rhs.d, &h)))
    }
}

impl Rational {
    /// Equal denominators make both cross-cancellations trivial. The
    /// product of two native pairs always fits the double-width layout.
    #[inline]
    fn product(&self, rhs: &Self, div: bool) -> Self {
        if let (Repr::Native(s, a, b), Repr::Native(t, c, d)) = (&self.0, &rhs.0) {
            let (c, d) = if div { (*d, *c) } else { (*c, *d) };
            // Preserve the signed-unit shortcut before materializing components.
            // The caller has already excluded a zero divisor.
            if *a == d && *b == c {
                return Self(Repr::Native(s ^ t, 1, 1));
            }
            if *b != d && (*a | *b | c | d) >> 64 == 0 {
                let (n, d) = super::product64(*a as u64, *b as u64, c as u64, d as u64);
                return Self(Repr::Native((s ^ t) && n != 0, n, d));
            }
            let neg = s ^ t;
            if *b == d && (*a | *b | c) >> 64 == 0 {
                let n = (*a as u64 as u128) * (c as u64 as u128);
                let d = (*b as u64 as u128) * (*b as u64 as u128);
                return Self(Repr::Native(neg && n != 0, n, d));
            }
            return Self::finish128(super::product128(neg, *a, *b, c, d), false);
        }
        self.general_product(rhs, div)
    }

    /// Keep unbounded arithmetic out of the native caller.
    #[inline(never)]
    fn general_product(&self, rhs: &Self, div: bool) -> Self {
        if let (Repr::Input(s, a), Repr::Input(t, b)) = (&self.0, &rhs.0) {
            use super::karatsuba::{base, square16};
            let (n, d) = if div { (&b.d, &b.n) } else { (&b.n, &b.d) };
            let neg = s ^ t;
            if a.d == *d {
                // A full 16-word input is at least 2^960, so both
                // products necessarily occupy 31 or 32 words.
                let top = if a.n == *n {
                    square16(&a.n)
                } else {
                    base(&a.n, n)
                };
                return Self(Repr::Block(
                    neg,
                    Box::new(Block {
                        n: top,
                        d: square16(&a.d),
                    }),
                ));
            }
            if a.d == *n && a.n == *d {
                return Self(Repr::Native(neg, 1, 1));
            }
        }
        if let (Repr::General(a), Repr::General(b)) = (&self.0, &rhs.0) {
            let (n, d) = if div { (&b.d, &b.n) } else { (&b.n, &b.d) };
            return a.product_components(n, d, a.neg ^ b.neg);
        }
        if let (Repr::Double(s, a, b), Repr::Double(t, c, d)) = (&self.0, &rhs.0) {
            let (c, d) = if div { (d, c) } else { (c, d) };
            if a == d && b == c {
                return Self(Repr::Native(s ^ t, 1, 1));
            }
        }
        if let (Some(a), Some(b)) = (self.bounded(), rhs.bounded()) {
            return Self::finish256(a.product(b, div), false);
        }
        let (a, b) = (self.parts(), rhs.parts());
        let (n, d) = if div { (&b.d, &b.n) } else { (&b.n, &b.d) };
        a.product_components(n, d, a.neg ^ b.neg)
    }
}

impl Components {
    /// Cancel both cross pairs unless a component is shared.
    fn product_components(&self, n: &Coeff, d: &Coeff, neg: bool) -> Rational {
        // A shared row component is already coprime to both opposite
        // components. This applies after reciprocal selection too.
        if self.d == *d {
            let top = if self.n == *n {
                super::square::square(n)
            } else {
                multiply(&self.n, n)
            };
            return Rational::reduced(neg, top, super::square::square(d));
        }
        if self.n == *n {
            return Rational::reduced(neg, super::square::square(n), multiply(&self.d, d));
        }
        // After reciprocal selection, each matched pair cancels to one.
        // Both matches give a signed unit, including x / (-x). Neither
        // matched magnitude can be zero because it equals a denominator.
        let first = self.n == *d;
        let second = self.d == *n;
        if first && second {
            return Rational::reduced(neg, Small(1), Small(1));
        }
        if first {
            let (c, b) = cross(n, &self.d);
            return Rational::reduced(neg, c.into_owned(), b.into_owned());
        }
        let (a, d) = cross(&self.n, d);
        if second {
            return Rational::reduced(neg, a.into_owned(), d.into_owned());
        }
        let (c, b) = cross(n, &self.d);
        Rational::reduced(neg, multiply(&a, &c), multiply(&b, &d))
    }
}
impl Rational {
    /// Exact quotient.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor.
    pub fn checked_div(&self, rhs: &Self) -> Result<Self, ConversionError> {
        if rhs.zero() {
            return Err(ConversionError::DivisionByZero);
        }
        Ok(self.product(rhs, true))
    }

    /// Multiplicative inverse.
    ///
    /// # Errors
    ///
    /// Rejects zero.
    pub fn checked_recip(&self) -> Result<Self, ConversionError> {
        if self.zero() {
            return Err(ConversionError::DivisionByZero);
        }
        Ok(Self(match &self.0 {
            Repr::Native(s, a, b) => Repr::Native(*s, *b, *a),
            Repr::Double(s, a, b) => Repr::Double(*s, *b, *a),
            Repr::Input(s, x) => Repr::Input(*s, Box::new(Block { n: x.d, d: x.n })),
            Repr::Block(s, x) => Repr::Block(*s, Box::new(Block { n: x.d, d: x.n })),
            Repr::General(p) => Repr::General(Components {
                neg: p.neg,
                n: p.d.clone(),
                d: p.n.clone(),
            }),
        }))
    }
}

impl Ord for Rational {
    fn cmp(&self, rhs: &Self) -> Ordering {
        if self.negative() != rhs.negative() {
            return rhs.negative().cmp(&self.negative());
        }
        if let (Some(a), Some(b)) = (self.bounded(), rhs.bounded()) {
            return a.compare(b);
        }
        let (a, b) = (self.parts(), rhs.parts());
        let cmp = a.n.mul(&b.d).cmp(&a.d.mul(&b.n));
        if a.neg { cmp.reverse() } else { cmp }
    }
}
impl PartialOrd for Rational {
    fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
        Some(self.cmp(rhs))
    }
}
impl Neg for Rational {
    type Output = Self;
    fn neg(mut self) -> Self {
        match &mut self.0 {
            Repr::Native(s, a, _) => *s = !*s && *a != 0,
            Repr::Double(s, ..) | Repr::Input(s, _) | Repr::Block(s, _) => *s = !*s,
            Repr::General(p) => p.neg = !p.neg,
        }
        self
    }
}
impl Neg for &Rational {
    type Output = Rational;
    fn neg(self) -> Rational {
        -self.clone()
    }
}

/// Forward owned and borrowed pairs to the same operation.
macro_rules! op {
    ($trait:ident,$method:ident,$kernel:ident,$flag:literal,$assign:ident) => {
        impl $trait for &Rational {
            type Output = Rational;
            #[inline]
            fn $method(self, rhs: Self) -> Rational {
                self.$kernel(rhs, $flag)
            }
        }
        impl $trait for Rational {
            type Output = Self;
            fn $method(mut self, rhs: Self) -> Self {
                self.$assign(&rhs);
                self
            }
        }
        impl $trait<&Rational> for Rational {
            type Output = Self;
            fn $method(mut self, rhs: &Rational) -> Self {
                self.$assign(rhs);
                self
            }
        }
        impl $trait<Rational> for &Rational {
            type Output = Rational;
            fn $method(self, rhs: Rational) -> Rational {
                self.$kernel(&rhs, $flag)
            }
        }
    };
}
op!(Add, add, sum, false, add_assign);
op!(Sub, sub, sum, true, sub_assign);
op!(Mul, mul, product, false, mul_assign);

operators! {
    [] Rational, [];
    / |a, b| check(a.checked_div(b));
    % |a, b| check(a.checked_rem(b));
}

impl AddAssign<&Self> for Rational {
    fn add_assign(&mut self, rhs: &Self) {
        self.assign_sum(rhs, false);
    }
}
impl SubAssign<&Self> for Rational {
    fn sub_assign(&mut self, rhs: &Self) {
        self.assign_sum(rhs, true);
    }
}
impl MulAssign<&Self> for Rational {
    fn mul_assign(&mut self, rhs: &Self) {
        *self = self.product(rhs, false);
    }
}

impl AddAssign for Rational {
    fn add_assign(&mut self, rhs: Self) {
        *self += &rhs;
    }
}
impl SubAssign for Rational {
    fn sub_assign(&mut self, rhs: Self) {
        *self -= &rhs;
    }
}
impl MulAssign for Rational {
    fn mul_assign(&mut self, rhs: Self) {
        *self *= &rhs;
    }
}

impl crate::Decimal {
    /// Exact numerical value without a quantum or signed zero.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values and expansions beyond the decimal limit.
    pub fn to_rational(&self) -> Result<Rational, ConversionError> {
        if !self.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if self.is_zero() {
            return Ok(Rational::ZERO);
        }
        if self.exp >= 0 {
            if self.exp > crate::MAX_PRECISION as i64 {
                return Err(ConversionError::Range);
            }
            return Ok(Rational::reduced(
                self.neg,
                self.coeff.scale(self.exp as usize).into(),
                Small(1),
            ));
        }
        if self.exp >= -38
            && let crate::Small(n) = self.coeff
        {
            let (num, den) = super::decimal_ratio(n, (-self.exp) as u32);
            return Ok(Rational::reduced(self.neg, Small(num), Small(den)));
        }
        let (n, d) = self.to_ratio()?;
        let (sign, n) = n.into_parts();
        Ok(Rational::reduced(sign == Sign::Minus, n.into(), d.into()))
    }
}

impl Rational {
    /// Integers for direct division, retaining inline magnitudes.
    pub(super) fn operands(&self) -> (crate::Decimal, crate::Decimal) {
        let p = self.parts();
        (
            crate::Decimal::raw(p.neg, p.n.decimal(), 0),
            crate::Decimal::raw(false, p.d.decimal(), 0),
        )
    }

    /// Round once according to the context and update its status.
    pub fn to_decimal(&self, cx: &mut crate::Context) -> crate::Decimal {
        let (a, b) = self.operands();
        cx.div(&a, &b)
    }

    /// Convert to an exact terminating decimal.
    ///
    /// # Errors
    ///
    /// Rejects repeating quotients and values outside the decimal limits.
    pub fn to_decimal_exact(&self) -> Result<crate::Decimal, crate::ExactDivisionError> {
        let (a, b) = self.operands();
        a.checked_div_exact(&b)
    }
}

impl Rational {
    /// Minimum denominator in a closed interval, breaking ties by magnitude.
    ///
    /// # Errors
    ///
    /// Rejects reversed endpoints.
    pub fn simplest_between(lo: &Self, hi: &Self) -> Result<Self, ConversionError> {
        if lo > hi {
            return Err(ConversionError::Invalid);
        }
        if lo.negative() != hi.negative() {
            return Ok(Self::ZERO);
        }
        let (a, b) = if lo.negative() { (hi, lo) } else { (lo, hi) };
        let (n, d) = super::approx::big_interval(
            a.magnitude(),
            a.denominator(),
            b.magnitude(),
            b.denominator(),
        );
        Ok(Rational::reduced(lo.negative(), n.into(), d.into()))
    }

    /// Exact expansion, starting at the mathematical floor.
    ///
    /// # Errors
    ///
    /// Forwards denominator validation from the ratio iterator.
    pub fn continued_fraction(&self) -> Result<crate::ContinuedFraction<BigInt>, ConversionError> {
        crate::ContinuedFraction::from_big_ratio(self.numerator(), self.denominator())
    }

    /// Successive reduced prefixes of the exact expansion.
    ///
    /// # Errors
    ///
    /// Forwards denominator validation from the ratio iterator.
    pub fn convergents(&self) -> Result<crate::Convergents<BigInt>, ConversionError> {
        Ok(self.continued_fraction()?.convergents())
    }

    /// Closest fraction under a positive denominator cap.
    ///
    /// # Errors
    ///
    /// Rejects a zero cap.
    pub fn limit_denominator(&self, max: u64) -> Result<Self, ConversionError> {
        let (n, d) = self.continued_fraction()?.limit_denominator(max)?;
        Self::from_ratio(n, d)
    }
}

/// A cap larger than the input component cannot exclude a prefix.
/// Avoid constructing enormous powers of two for loose budgets.
fn cap(x: &BigUint, bits: u32) -> BigUint {
    if x.bits() <= u64::from(bits) {
        x.clone()
    } else {
        (BigUint::from(1u8) << bits) - 1u8
    }
}

impl Rational {
    /// Limit absolute numerator and denominator bit lengths, excluding the sign.
    ///
    /// # Errors
    ///
    /// Rejects zero bit counts and directions with no admissible value.
    pub fn limit_bits(
        &self,
        n: u32,
        d: u32,
        mode: crate::RationalRounding,
    ) -> Result<Self, ConversionError> {
        if n == 0 || d == 0 {
            return Err(ConversionError::Invalid);
        }
        let (a, b) = (self.magnitude(), self.denominator());
        let (p, q) = (cap(&a, n), cap(&b, d));
        let (x, y) = super::approx::big_bounded(a, b, p, q, self.negative(), mode)?;
        Ok(Rational::reduced(self.negative(), x.into(), y.into()))
    }

    /// Directed or nearest approximation under a denominator cap.
    ///
    /// # Errors
    ///
    /// Rejects a zero bound.
    pub fn limit_denominator_round(
        &self,
        max: u64,
        mode: crate::RationalRounding,
    ) -> Result<Self, ConversionError> {
        let (x, y) = super::approx::big_bounded(
            self.magnitude(),
            self.denominator(),
            self.magnitude(),
            max.into(),
            self.negative(),
            mode,
        )?;
        Ok(Rational::reduced(self.negative(), x.into(), y.into()))
    }
}

/// Raise one component by repeated squaring. A power of zero is one.
fn power(x: &Coeff, mut e: u32) -> Coeff {
    let mut x = x.clone();
    let mut y = Small(1);
    while e != 0 {
        if e & 1 != 0 {
            y = multiply(&y, &x);
        }
        e >>= 1;
        if e != 0 {
            x = super::square::square(&x);
        }
    }
    y
}

/// Keep exact roots of compact integers in the shared bounded implementation.
fn root(x: &Coeff, k: u32) -> Result<Coeff, ConversionError> {
    if let Small(n) = x {
        let value = super::Parts {
            neg: false,
            n: super::extend(*n),
            d: super::Wide::ONE,
        };
        return Ok(Small(super::short(value.root(k)?.n)));
    }
    let a = x.as_big();
    if u64::from(k) >= a.bits() {
        return Err(ConversionError::Inexact);
    }
    let y = a.nth_root(k);
    if y.pow(k) != *a {
        return Err(ConversionError::Inexact);
    }
    Ok(y.into())
}

impl Rational {
    /// Raise to a signed integer power by repeated squaring. Zero to zero is one.
    ///
    /// ```
    /// use numkit::{ConversionError, Rational};
    /// let x = Rational::new(-3, 2)?;
    /// assert_eq!(x.checked_powi(-3)?, Rational::new(-8, 27)?);
    /// assert_eq!(x.checked_powi(i32::MAX), Err(ConversionError::Range));
    /// # Ok::<(), ConversionError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Rejects negative powers of zero. Returns [`ConversionError::Range`]
    /// instead of a numerator or denominator that is certain to exceed
    /// [`MAX_PRECISION`](crate::MAX_PRECISION) digits. The bound uses bit
    /// lengths, so a power of a small number can be up to 1.6 times as long.
    pub fn checked_powi(&self, k: i32) -> Result<Self, ConversionError> {
        /// Bits of the longest component. 3402/1024 exceeds log2(10).
        const LIMIT: u64 = crate::MAX_PRECISION as u64 * 3402 / 1024;
        if self.zero() && k < 0 {
            return Err(ConversionError::DivisionByZero);
        }
        let e = k.unsigned_abs();
        let neg = self.negative() && e & 1 != 0;
        if let Repr::Native(_, n, d) = self.0 {
            // Both powers fit in 128 bits, so no product can overflow.
            let bits = u128::BITS - (n | d).leading_zeros();
            if u64::from(bits) * u64::from(e) <= 128 {
                let (n, d) = (n.pow(e), d.pow(e));
                let (n, d) = if k < 0 { (d, n) } else { (n, d) };
                return Ok(Self(Repr::Native(neg, n, d)));
            }
        }
        let p = self.parts();
        // x >= 2^(bits - 1), so this never rejects a shorter result.
        let bits = p.n.as_big().bits().max(p.d.as_big().bits());
        let bits = bits.saturating_sub(1);
        if bits.saturating_mul(e.into()) > LIMIT {
            return Err(ConversionError::Range);
        }
        // Powers of coprime components stay coprime.
        let (n, d) = (power(&p.n, e), power(&p.d, e));
        let (n, d) = if k < 0 { (d, n) } else { (n, d) };
        Ok(Rational::reduced(neg, n, d))
    }

    /// Exact real root of a positive degree.
    ///
    /// # Errors
    ///
    /// Rejects zero degrees, even roots of negatives and irrational results.
    pub fn nth_root_exact(&self, k: u32) -> Result<Self, ConversionError> {
        if k == 0 || (self.negative() && k.is_multiple_of(2)) {
            return Err(ConversionError::Invalid);
        }
        let p = self.parts();
        Ok(Rational::reduced(
            self.negative(),
            root(&p.n, k)?,
            root(&p.d, k)?,
        ))
    }

    /// Exact square root.
    ///
    /// # Errors
    ///
    /// Rejects negative inputs and irrational results.
    pub fn sqrt_exact(&self) -> Result<Self, ConversionError> {
        self.nth_root_exact(2)
    }

    /// Exact cube root.
    ///
    /// # Errors
    ///
    /// Rejects irrational results.
    pub fn cbrt_exact(&self) -> Result<Self, ConversionError> {
        self.nth_root_exact(3)
    }

    /// Signed remainder after truncating division.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor.
    pub fn checked_rem(&self, rhs: &Self) -> Result<Self, ConversionError> {
        let q = self.checked_div(rhs)?;
        Ok(self - q.trunc() * rhs)
    }

    /// Round to an integer with an exact midpoint comparison.
    pub fn round(&self, mode: crate::Rounding) -> Self {
        let p = self.parts();
        let (mut n, r) = p.n.div_rem(&p.d);
        if r != Small(0) && mode.increment(self.negative(), n.last(), r.add(&r).cmp(&p.d)) {
            n = n.add(&Small(1));
        }
        Rational::reduced(self.negative(), n, Small(1))
    }
    /// Greatest integer at or below this value.
    pub fn floor(&self) -> Self {
        self.round(crate::Rounding::Floor)
    }
    /// Least integer at or above this value.
    pub fn ceil(&self) -> Self {
        self.round(crate::Rounding::Ceiling)
    }
    /// Integral part toward zero.
    pub fn trunc(&self) -> Self {
        self.round(crate::Rounding::Down)
    }
    /// Signed fractional part.
    pub fn fract(&self) -> Self {
        self - self.trunc()
    }
}
