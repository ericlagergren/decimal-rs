//! Bounded decimal intermediates. A fixed-width product has at most 78
//! digits. Alignment keeps the leading 81 positions and a sticky bit.
//! Near cancellation is therefore always performed on exact integers.

use core::cmp::Ordering;

pub(crate) use ruint::aliases::U512 as Wide;

use crate::{ConversionError, Kind, Rounding, interchange::Decoded};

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

/// Power of ten for a bounded intermediate. Callers use at most 153 digits.
pub(crate) fn ten(n: usize) -> Wide {
    if n <= 38 {
        Wide::from(10u128.pow(n as u32))
    } else {
        Wide::from(10).pow(Wide::from(n))
    }
}

/// Decimal length including a single digit for zero.
pub(crate) fn digits(m: Wide) -> i64 {
    if m.bit_len() <= 128 {
        return i64::from(m.wrapping_to::<u128>().max(1).ilog10()) + 1;
    }
    let n = ((m.bit_len() - 1) * 1233) >> 12;
    n as i64 + 1 + i64::from(m >= ten(n + 1))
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
    /// Constructs a finite word before encoding.
    pub(crate) const fn finite(neg: bool, coeff: u128, exp: i64) -> Self {
        Self {
            neg,
            kind: Kind::Finite,
            coeff,
            exp,
        }
    }

    /// Constructs a special value with zero payload.
    pub(crate) const fn special(neg: bool, kind: Kind) -> Self {
        Self {
            neg,
            kind,
            coeff: 0,
            exp: 0,
        }
    }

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

    /// Drop low places with a sticky bit and the relation to a midpoint.
    pub(crate) fn cut(self, n: i64) -> (Wide, bool, Ordering) {
        if n <= 0 {
            return (self.m, self.tail, Ordering::Less);
        }
        if n > 153 {
            return (Wide::ZERO, self.tail || !self.m.is_zero(), Ordering::Less);
        }
        if n <= 38 && self.m.bit_len() <= 128 {
            let m = self.m.wrapping_to::<u128>();
            let d = 10u128.pow(n as u32);
            let r = m % d;
            return (
                Wide::from(m / d),
                self.tail || r != 0,
                r.cmp(&(d / 2)).then(self.tail.cmp(&false)),
            );
        }
        let d = ten(n as usize);
        let (q, r) = self.m.div_rem(d);
        (
            q,
            self.tail || !r.is_zero(),
            r.cmp(&(d >> 1usize)).then(self.tail.cmp(&false)),
        )
    }

    /// Convert to a fixed scale, rejecting discarded nonzero digits in exact mode.
    pub(crate) fn scaled(self, scale: u8, mode: Option<Rounding>) -> Result<u128, ConversionError> {
        if self.m.is_zero() && !self.tail {
            return Ok(0);
        }
        let k = self.e + i64::from(scale);
        if k > 38 {
            return Err(ConversionError::Range);
        }
        let (mut q, lost, half) = self.cut(-k);
        if q.bit_len() > 128 {
            return Err(ConversionError::Range);
        }
        if k > 0 {
            q *= ten(k as usize);
        }
        if lost {
            let r = mode.ok_or(ConversionError::Inexact)?;
            if r.increment(self.neg, (q % Wide::from(10)).wrapping_to(), half) {
                q += Wide::ONE;
            }
        }
        u128::try_from(q).map_err(|_| ConversionError::Range)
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
