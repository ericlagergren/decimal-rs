//! Compact products have at most 78 digits. Their sums keep 81 positions
//! and a sticky bit. Fixed256 products use a separate full-width FMA finish
//! so that the compact alignment limit never applies to 154-digit products.

mod scaled;

use core::cmp::Ordering;

pub(crate) use ruint::aliases::U512 as Wide;

use crate::{Kind, interchange::Decoded};

/// Magnitude, sign and quantum before rounding to the destination.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Value {
    /// Absolute coefficient, including any explicit guard digits.
    pub(crate) m: Wide,
    /// Power of ten multiplying the integer.
    pub(crate) e: i64,
    /// Sign, including the sign of zero.
    pub(crate) neg: bool,
    /// The magnitude has an additional positive fraction below one unit.
    pub(crate) tail: bool,
}

/// All powers of ten that fit in eight limbs. A single table is shared
/// by digit counting and the arithmetic that needs an explicit divisor.
#[expect(
    clippy::indexing_slicing,
    reason = "the compiler evaluates every table write and checks the carry"
)]
pub(crate) static POWERS: [Wide; 155] = {
    let mut powers = [Wide::ONE; 155];
    let mut i = 1;
    while i < powers.len() {
        let mut limbs = powers[i - 1].into_limbs();
        let mut carry = 0;
        let mut j = 0;
        while j < limbs.len() {
            let product = limbs[j] as u128 * 10 + carry;
            limbs[j] = product as u64;
            carry = product >> 64;
            j += 1;
        }
        assert!(carry == 0);
        powers[i] = Wide::from_limbs(limbs);
        i += 1;
    }
    powers
};

/// Power of ten for a bounded intermediate. Keep wrapping behavior
/// outside the representable range.
#[inline]
pub(crate) fn ten(n: usize) -> Wide {
    match POWERS.get(n) {
        Some(&v) => v,
        None => Wide::from(10).pow(Wide::from(n)),
    }
}

/// Decimal length including a single digit for zero.
#[expect(
    clippy::indexing_slicing,
    reason = "a top bit at most 511 gives n + 1 <= 154"
)]
pub(crate) fn digits(m: Wide) -> i64 {
    if m.bit_len() <= 128 {
        return i64::from(m.wrapping_to::<u128>().max(1).ilog10()) + 1;
    }
    let n = ((m.bit_len() - 1) * 1233) >> 12;
    n as i64 + 1 + i64::from(m >= POWERS[n + 1])
}

/// Integer square root by monotone Newton iteration from above.
pub(crate) fn isqrt<const B: usize, const L: usize>(n: ruint::Uint<B, L>) -> ruint::Uint<B, L> {
    if n.bit_len() <= 128 {
        return ruint::Uint::<B, L>::from(n.wrapping_to::<u128>().isqrt());
    }
    let mut x = ruint::Uint::<B, L>::ONE << n.bit_len().div_ceil(2);
    loop {
        let next = (x + n / x) >> 1usize;
        if next >= x {
            return x;
        }
        x = next;
    }
}

impl Decoded {
    /// Converts a finite word to the working precision.
    pub(crate) fn wide(self) -> Value {
        Value::new(self.neg, Wide::from(self.coeff), self.exp)
    }

    /// Compares magnitudes, aligning only when the leading positions agree.
    pub(crate) fn magnitude(self, b: Self) -> Ordering {
        if self.kind == Kind::Infinite || b.kind == Kind::Infinite {
            return (self.kind == Kind::Infinite).cmp(&(b.kind == Kind::Infinite));
        }
        if self.coeff == 0 || b.coeff == 0 || self.exp == b.exp {
            return self.coeff.cmp(&b.coeff);
        }
        let x = self.exp + i64::from(self.coeff.ilog10());
        let y = b.exp + i64::from(b.coeff.ilog10());
        x.cmp(&y).then_with(|| {
            let e = self.exp.min(b.exp);
            (Wide::from(self.coeff) * ten((self.exp - e) as usize))
                .cmp(&(Wide::from(b.coeff) * ten((b.exp - e) as usize)))
        })
    }

    /// Orders all representations, including signed zeros and NaN diagnostics.
    pub(crate) fn total_cmp(self, b: Self) -> Ordering {
        if self.neg != b.neg {
            return b.neg.cmp(&self.neg);
        }
        let c = match (self.kind >= Kind::Quiet, b.kind >= Kind::Quiet) {
            (true, true) => b.kind.cmp(&self.kind).then(self.coeff.cmp(&b.coeff)),
            (false, false) => self.magnitude(b).then(self.exp.cmp(&b.exp)),
            (x, y) => x.cmp(&y),
        };
        if self.neg { c.reverse() } else { c }
    }

    /// Numerical order collapses zeros and ignores different quantum exponents.
    pub(crate) fn compare(self, b: Self) -> Option<Ordering> {
        if self.kind >= Kind::Quiet || b.kind >= Kind::Quiet {
            return None;
        }
        if self.kind == Kind::Finite && b.kind == Kind::Finite && self.coeff == 0 && b.coeff == 0 {
            return Some(Ordering::Equal);
        }
        if self.neg != b.neg {
            return Some(b.neg.cmp(&self.neg));
        }
        let c = self.magnitude(b);
        Some(if self.neg { c.reverse() } else { c })
    }
}

impl Value {
    /// An exact signed integer multiplied by a power of ten.
    pub(crate) const fn new(neg: bool, m: Wide, e: i64) -> Self {
        Self {
            neg,
            m,
            e,
            tail: false,
        }
    }

    /// Exponent of the most significant digit.
    pub(crate) fn adjusted(self) -> i64 {
        self.e + digits(self.m) - 1
    }

    /// Resolve shifts outside the range of nontrivial power-of-ten divisors.
    /// A zero shift passes the sticky bit through. Its midpoint comparison
    /// is a placeholder, so rounding a tail requires a positive shift.
    #[inline]
    pub(crate) fn cut_boundary(self, n: i64) -> Option<(Wide, bool, Ordering)> {
        if n <= 0 {
            return Some((self.m, self.tail, Ordering::Less));
        }
        // 10^154 fits in 512 bits. Even twice Wide::MAX is below 10^155.
        if n > 154 {
            return Some((Wide::ZERO, self.tail || !self.m.is_zero(), Ordering::Less));
        }
        None
    }

    /// Drop low places with a sticky bit and the relation to a midpoint.
    pub(crate) fn cut(self, n: i64) -> (Wide, bool, Ordering) {
        if let Some(result) = self.cut_boundary(n) {
            return result;
        }
        if n <= 38 && self.m.bit_len() <= 128 {
            let m = self.m.wrapping_to::<u128>();
            let d = 10u128.pow(n as u32);
            let (q, lost, side) = crate::midpoint::cut_compact(m, d, self.tail);
            return (Wide::from(q), lost, side);
        }
        let d = ten(n as usize);
        let (q, r) = self.m.div_rem(d);
        let (lost, side) =
            crate::midpoint::with_tail(!r.is_zero(), r.cmp(&(d >> 1usize)), self.tail);
        (q, lost, side)
    }

    /// Discard digits selected to leave at most 34 significant digits.
    #[inline]
    pub(crate) fn cut_significand(self, n: i64) -> (u128, bool, Ordering) {
        let (q, lost, half) = self.cut(n);
        (q.wrapping_to(), lost, half)
    }

    /// Whether the exact input is zero, including discarded digits.
    #[inline]
    pub(crate) fn exact_zero(self) -> bool {
        self.m.is_zero() && !self.tail
    }

    /// Narrow only after removing all requested positions. None records
    /// an already out-of-range quotient, before any rounding increment.
    #[inline]
    pub(crate) fn cut_word(self, n: i64) -> (Option<u128>, bool, Ordering) {
        let (q, lost, half) = self.cut(n);
        (u128::try_from(q).ok(), lost, half)
    }

    /// Multiply two input coefficients exactly.
    pub(crate) fn product(a: Decoded, b: Decoded) -> Self {
        Self::new(
            a.neg ^ b.neg,
            Wide::from(a.coeff) * Wide::from(b.coeff),
            a.exp + b.exp,
        )
    }

    /// Add two exact terms. If alignment discards a nonzero fraction on
    /// subtraction, borrow one unit so the implicit tail stays positive.
    pub(crate) fn sum(self, b: Self, floor: bool) -> Self {
        let low = self.e.min(b.e);
        let cancel = if self.neg == b.neg { self.neg } else { floor };
        if self.m.is_zero() && b.m.is_zero() {
            return Self::new(cancel, Wide::ZERO, low);
        }
        let lead = |v: Self| {
            if v.m.is_zero() {
                i64::MIN
            } else {
                v.adjusted()
            }
        };
        let e = low.max(lead(self).max(lead(b)) - 80);
        let align = |v: Self| {
            if v.m.is_zero() {
                (Wide::ZERO, false)
            } else if v.e >= e {
                (v.m * ten((v.e - e) as usize), false)
            } else {
                let (q, t, _) = v.cut(e - v.e);
                (q, t)
            }
        };
        let (a, ta) = align(self);
        let (bmag, tb) = align(b);
        let (neg, m) = if self.neg == b.neg {
            (self.neg, a + bmag)
        } else if a > bmag {
            (self.neg, a - bmag - Wide::from(tb))
        } else if bmag > a {
            (b.neg, bmag - a - Wide::from(ta))
        } else {
            (cancel, Wide::ZERO)
        };
        Self {
            neg,
            m,
            e,
            tail: ta || tb,
        }
    }

    /// Generate a quotient with at least one guard digit. For exact
    /// results remove only the zeros introduced by the division.
    pub(crate) fn quotient(a: Decoded, b: Decoded, precision: i64) -> Self {
        let shift =
            (precision + 1 + i64::from(b.coeff.ilog10()) - i64::from(a.coeff.ilog10())).max(0);
        // The scaled dividend for decimal32 and decimal64 fits u128.
        // Exact quotients often introduce a long run of trailing zeros.
        if shift <= 38
            && let Some(m) = a.coeff.checked_mul(10u128.pow(shift as u32))
        {
            let mut q = m / b.coeff;
            let tail = !m.is_multiple_of(b.coeff);
            let mut e = a.exp - b.exp - shift;
            if !tail {
                while e < a.exp - b.exp && q.is_multiple_of(10) {
                    q /= 10;
                    e += 1;
                }
            }
            return Self {
                neg: a.neg ^ b.neg,
                m: Wide::from(q),
                e,
                tail,
            };
        }
        let (q, r) = (Wide::from(a.coeff) * ten(shift as usize)).div_rem(Wide::from(b.coeff));
        let mut z = Self::new(a.neg ^ b.neg, q, a.exp - b.exp - shift);
        z.tail = !r.is_zero();
        if !z.tail {
            z.strip(shift);
        }
        z
    }

    /// Quotient for nonzero coefficients of up to 77 digits. A 1024-bit
    /// numerator leaves room for the operand, guard and quotient digits.
    pub(crate) fn long_quotient(a: Self, b: Self, precision: i64) -> Self {
        use ruint::aliases::U1024;
        let shift = (precision + 1 + digits(b.m) - digits(a.m)).max(0);
        let m = U1024::from(a.m) * U1024::from(10).pow(U1024::from(shift));
        let (q, r) = m.div_rem(U1024::from(b.m));
        let mut z = Self::new(a.neg ^ b.neg, Wide::from(q), a.e - b.e - shift);
        z.tail = !r.is_zero();
        if !z.tail {
            z.strip(shift);
        }
        z
    }

    /// Strip up to n low zeros without changing the value.
    pub(crate) fn strip(&mut self, n: i64) {
        let d = Wide::from(10);
        for _ in 0..n {
            let (q, r) = self.m.div_rem(d);
            if !r.is_zero() {
                break;
            }
            self.m = q;
            self.e += 1;
        }
    }

    /// Exact root when possible, otherwise a root with a guard digit
    /// and the nonzero remainder of the integer square root.
    pub(crate) fn sqrt(self, precision: i64) -> Self {
        let e = self.e.div_euclid(2);
        if self.m.is_zero() {
            return Self::new(self.neg, Wide::ZERO, e);
        }
        if precision > 75 {
            use ruint::aliases::U1024;
            let odd = self.e.rem_euclid(2);
            let shift = (precision + 1 - (digits(self.m) + odd + 1) / 2).max(0);
            let scaled = U1024::from(self.m) * U1024::from(10).pow(U1024::from(2 * shift + odd));
            let root = isqrt(scaled);
            let mut z = Self::new(false, Wide::from(root), e - shift);
            z.tail = root * root != scaled || self.tail;
            if !z.tail {
                z.strip(shift);
            }
            return z;
        }
        let m = if self.e.rem_euclid(2) != 0 {
            self.m * Wide::from(10)
        } else {
            self.m
        };
        let shift = (precision + 1 - (digits(m) + 1) / 2).max(0);
        let scaled = m * ten((2 * shift) as usize);
        let root = isqrt(scaled);
        let mut z = Self::new(false, root, e - shift);
        z.tail = root * root != scaled || self.tail;
        if !z.tail {
            z.strip(shift);
        }
        z
    }
}

#[cfg(test)]
mod tests {
    use super::{Ordering, Value, Wide, ten};

    /// Exercise both sides of the last representable power-of-ten divisor.
    #[test]
    fn cut_at_capacity() {
        let d = ten(154);
        let half = d >> 1usize;
        let zero = Wide::ZERO;
        let one = Wide::ONE;
        assert!(d.checked_mul(Wide::from(10)).is_none());
        let cut = |m, tail, n| {
            Value {
                tail,
                ..Value::new(false, m, 0)
            }
            .cut(n)
        };
        assert_eq!(cut(half - one, true, 154), (zero, true, Ordering::Less));
        assert_eq!(cut(half, false, 154), (zero, true, Ordering::Equal));
        assert_eq!(cut(half, true, 154), (zero, true, Ordering::Greater));
        assert_eq!(cut(d, false, 154), (one, false, Ordering::Less));
        assert_eq!(cut(Wide::MAX, true, 154), (one, true, Ordering::Less));
        assert_eq!(cut(Wide::MAX, true, 155), (zero, true, Ordering::Less));
    }

    /// Cross-check the Rust dispatch, power table boundaries and wide
    /// division against exact integers with an explicit third of a unit.
    #[cfg(feature = "alloc")]
    #[test]
    fn cut_against_rationals() {
        use crate::BigUint;

        let big = |x: Wide| BigUint::from_bytes_le(&x.to_le_bytes::<64>());
        for n in 1..=154 {
            let d = ten(n);
            let divisor = BigUint::from(10u8).pow(n as u32);
            assert_eq!(big(d), divisor);
            let half = d >> 1usize;
            let one = Wide::ONE;
            for m in [
                Wide::ZERO,
                half - one,
                half,
                half + one,
                d - one,
                d,
                d + one,
                Wide::MAX,
            ] {
                let digits = if m.is_zero() {
                    1
                } else {
                    big(m).to_str_radix(10).len()
                };
                assert_eq!(super::digits(m) as usize, digits);
                for tail in [false, true] {
                    let v = Value {
                        tail,
                        ..Value::new(false, m, 0)
                    };
                    let (q, lost, side) = v.cut(n as i64);
                    let num = big(m) * 3u8 + u8::from(tail);
                    let den = &divisor * 3u8;
                    let rem = &num % &den;
                    assert_eq!(big(q), &num / &den);
                    assert_eq!(lost, rem != BigUint::ZERO);
                    assert_eq!(side, (rem * 2u8).cmp(&den));
                }
            }
        }
    }
}
