//! Exact terms and alignment before a single final rounding.

#[cfg(verus_keep_ghost)]
use vstd::{
    arithmetic::power::pow,
    prelude::{SpecAdd, SpecMul, SpecNeg, SpecOrd, SpecSub, int, nat, proof, verus_spec},
};

use super::{Decoded, Value, Wide, accumulate, limbs};
#[cfg(verus_keep_ghost)]
use crate::{limb_math::high, term_math as math};

impl Decoded {
    /// Convert a finite word to an exact term.
    #[inline]
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires -2500000000 <= self.exp <= 2500000000,
        ensures math::exact(z), z.neg == self.neg, z.e == self.exp, math::mag(z) == self.coeff,
    ))]
    pub(crate) const fn wide(self) -> Value {
        let m = Wide::from_limbs(limbs::expand(self.coeff));
        #[cfg(verus_keep_ghost)]
        proof! {
            crate::accumulate_math::capacity();
            math::short(self.coeff as int,m.digits as int);
        }
        Value {
            neg: self.neg,
            m,
            e: self.exp,
            tail: false,
        }
    }
}

#[cfg_attr(verus_keep_ghost, vstd::prelude::verus_verify)]
impl Value {
    /// Multiply two input coefficients exactly.
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires -2500000000 <= a.exp <= 2500000000, -2500000000 <= b.exp <= 2500000000,
        ensures math::exact(z), math::mag(z) == a.coeff as int * b.coeff,
            z.neg == (a.neg != b.neg), z.e == a.exp+b.exp, math::guarded(z,79),
    ))]
    pub(crate) const fn product(a: Decoded, b: Decoded) -> Self {
        let m = Wide::from_limbs(accumulate::product(a.coeff, b.coeff));
        #[cfg(verus_keep_ghost)]
        proof! { math::short(high(m.a,0),m.digits as int); }
        Self {
            neg: a.neg ^ b.neg,
            m,
            e: a.exp + b.exp,
            tail: false,
        }
    }

    /// Combine two exact products. Subtraction is folded into the last sign
    /// by the caller, after inspecting special values.
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires math::operand(a), math::operand(b), math::operand(c), math::operand(d),
        ensures math::guarded(z,79),
    ))]
    pub(crate) const fn products(
        a: Decoded,
        b: Decoded,
        c: Decoded,
        d: Decoded,
        floor: bool,
    ) -> Self {
        Self::product(a, b).sum(Self::product(c, d), floor)
    }

    /// A zero term constrains the preferred exponent but has no leading digit.
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires math::exact(self), ensures z == math::lead(self),
    ))]
    const fn lead(self) -> i64 {
        if self.exact_zero() {
            i64::MIN
        } else {
            self.adjusted()
        }
    }

    /// Return the integral part and whether a fraction remains at exponent e.
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires math::exact(self), -5000000080 <= e <= 5000000080, math::lead(self) <= e+80,
        ensures math::aligned(self,e,high(z.0,0),z.1),
    ))]
    const fn align(self, e: i64) -> ([u64; 8], bool) {
        if self.exact_zero() {
            #[cfg(verus_keep_ghost)]
            proof! {
                reveal_with_fuel(high,9);
                if self.e < e { vstd::arithmetic::power::lemma_pow_positive(10,(e-self.e) as nat); }
            }
            ([0; 8], false)
        } else if self.e >= e {
            #[cfg(verus_keep_ghost)]
            proof! {
                math::align_up(self,e);
                vstd::arithmetic::power::lemma_pow_strictly_increases(10,81,124);
            }
            (
                accumulate::scale(self.m.into_limbs(), (self.e - e) as u32),
                false,
            )
        } else {
            let (q, t, _) = self.cut(e - self.e);
            (q.into_limbs(), t)
        }
    }

    /// Keep 81 leading positions. If a subtrahend loses a nonzero
    /// fraction, borrow one unit to leave a strictly positive tail.
    #[cfg_attr(verus_keep_ghost, verus_spec(z =>
        requires math::exact(self),math::exact(b),
        ensures math::sum(self,b,floor,z), math::guarded(z,79),
    ))]
    pub(crate) const fn sum(self, b: Self, floor: bool) -> Self {
        let low = if self.e < b.e { self.e } else { b.e };
        let (x, y) = (self.lead(), b.lead());
        let top = if x > y { x } else { y };
        let e = if top == i64::MIN || low > top - 80 {
            low
        } else {
            top - 80
        };
        let (x, ta) = self.align(e);
        let (y, tb) = b.align(e);
        #[cfg(verus_keep_ghost)]
        proof! { math::separation(self,b,e,high(x,0),high(y,0),ta,tb); }
        let (neg, words) = if self.neg == b.neg {
            (self.neg, accumulate::combine(x, 1, y, false, false))
        } else if accumulate::greater(x, y) {
            (self.neg, accumulate::combine(x, 1, y, true, tb))
        } else if accumulate::greater(y, x) {
            (b.neg, accumulate::combine(y, 1, x, true, ta))
        } else {
            #[cfg(verus_keep_ghost)]
            proof! { reveal_with_fuel(high,9); }
            (floor, [0; 8])
        };
        Self {
            neg,
            m: Wide::from_limbs(words),
            e,
            tail: ta || tb,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Decoded, Value, Wide};
    use crate::bounded::ten;

    /// Stress the two cross-products and the carry from the low half.
    #[test]
    fn full_products() {
        let inputs = [0, 1, u64::MAX as u128, 1 << 64, (1 << 127) + 1, u128::MAX];
        for a in inputs {
            for b in inputs {
                let p =
                    Value::product(Decoded::finite(true, a, -22), Decoded::finite(false, b, 15));
                assert_eq!(p.m, Wide::from(a) * Wide::from(b));
                assert_eq!((p.neg, p.e, p.tail), (true, -7, false));
            }
        }
    }

    /// Losing one digit below the window borrows a unit only for
    /// subtraction. Exercise both operand orders and a gap beyond capacity.
    #[test]
    fn borrow_at_window() {
        let large = Value::new(false, Wide::ONE, 80);
        for e in [-1, -155, -2_147_483_647] {
            let small = Value::new(true, Wide::from(19), e);
            let q = if e == -1 { Wide::ONE } else { Wide::ZERO };
            for (a, b) in [(large, small), (small, large)] {
                let z = a.sum(b, false);
                assert_eq!(
                    (z.neg, z.m, z.e, z.tail),
                    (false, ten(80) - q - Wide::ONE, 0, true)
                );
            }
            let z = large.sum(
                Value {
                    neg: false,
                    ..small
                },
                false,
            );
            assert_eq!((z.m, z.tail), (ten(80) + q, true));
        }
        let z = large.sum(Value::new(true, Wide::from(10), -1), false);
        assert_eq!((z.m, z.tail), (ten(80) - Wide::ONE, false));
        for floor in [true, false] {
            let z = large.sum(Value { neg: true, ..large }, floor);
            assert_eq!((z.neg, z.m, z.e, z.tail), (floor, Wide::ZERO, 80, false));
        }
    }
}
