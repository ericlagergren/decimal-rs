//! Comparisons and operations on logical operands.

use alloc::{string::ToString, vec::Vec};
use core::cmp::Ordering;

use crate::{Context, Decimal, Small, Status, coeff::ten};
impl Context {
    /// Compares operands, propagating NaNs.
    pub fn compare(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        Decimal::from(x.partial_cmp(y).unwrap_or(Ordering::Equal) as i8)
    }

    /// As compare, but signals invalid operation for every NaN.
    pub fn compare_signal(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        if x.is_nan() || y.is_nan() {
            self.flags |= Status::INVALID_OPERATION;
        }
        self.compare(x, y)
    }

    /// Smaller number, ignoring a single quiet NaN.
    pub fn min(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        self.select(x, y, false, false)
    }

    /// Larger number, ignoring a single quiet NaN.
    pub fn max(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        self.select(x, y, true, false)
    }

    /// Smaller magnitude, using numerical order to break ties.
    pub fn min_mag(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        self.select(x, y, false, true)
    }

    /// Larger magnitude, using numerical order to break ties.
    pub fn max_mag(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        self.select(x, y, true, true)
    }

    /// Choose an extremum by value or magnitude, breaking ties by total
    /// order.
    fn select(&mut self, x: &Decimal, y: &Decimal, max: bool, mag: bool) -> Decimal {
        if x.is_signaling() || y.is_signaling() || (x.is_nan() && y.is_nan()) {
            return self.nan(&[x, y]).unwrap_or(Decimal::NAN);
        }
        if x.is_nan() {
            return self.round(y);
        }
        if y.is_nan() {
            return self.round(x);
        }
        let c = if mag {
            x.cmp_mag(y).then_with(|| x.total_cmp(y))
        } else {
            x.total_cmp(y)
        };
        self.round(if c.is_gt() == max { x } else { y })
    }

    /// Adjusted exponent as a decimal.
    pub fn logb(&mut self, x: &Decimal) -> Decimal {
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_infinite() {
            return Decimal::INFINITY;
        }
        if x.is_zero() {
            self.flags |= Status::DIVISION_BY_ZERO;
            return -Decimal::INFINITY;
        }
        self.round(&x.adjusted().into())
    }

    /// Multiplies by ten raised to the integer second operand.
    pub fn scaleb(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let Ok(n) = i64::try_from(y) else {
            return self.invalid();
        };
        if y.exp != 0 || n.unsigned_abs() > 2 * (self.emax as u64 + self.p as u64) {
            return self.invalid();
        }
        if !x.is_finite() {
            return x.clone();
        }
        self.finish(Decimal::raw(x.neg, x.coeff.clone(), x.exp + n), false)
    }

    /// Shifts coefficient digits left for a positive count and right for a negative count.
    pub fn shift(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        self.move_digits(x, y, false)
    }

    /// Rotates the precision-wide coefficient by a signed count.
    pub fn rotate(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        self.move_digits(x, y, true)
    }

    /// Shift or rotate a precision-wide window of decimal digits.
    fn move_digits(&mut self, x: &Decimal, y: &Decimal, rotate: bool) -> Decimal {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let Ok(n) = i64::try_from(y) else {
            return self.invalid();
        };
        if y.exp != 0 || n.unsigned_abs() > self.p as u64 {
            return self.invalid();
        }
        if x.is_infinite() {
            return x.clone();
        }
        let mut z = x.clone();
        if x.precision() > self.p {
            z.coeff = (x.coefficient() % ten(self.p)).into();
        }
        if !rotate && n < 0 {
            z.coeff = z.coeff.discard(-n, false).0;
        } else {
            let k = if rotate {
                n.rem_euclid(self.p as i64)
            } else {
                n
            } as usize;
            if k > 0 {
                let (hi, lo) = z.coeff.div_rem(&Small(1).scale(self.p - k));
                z.coeff = lo.scale(k);
                if rotate {
                    z.coeff = z.coeff.add(&hi);
                }
            }
        }
        z
    }

    /// Digitwise AND of nonnegative logical operands.
    pub fn and(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        self.logic(x, y, |a, b| a & b)
    }

    /// Digitwise OR.
    pub fn or(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        self.logic(x, y, |a, b| a | b)
    }

    /// Digitwise exclusive OR.
    pub fn xor(&mut self, x: &Decimal, y: &Decimal) -> Decimal {
        self.logic(x, y, |a, b| a ^ b)
    }

    /// Inverts logical digits within the current precision.
    pub fn invert(&mut self, x: &Decimal) -> Decimal {
        self.logic(x, &Decimal::ZERO, |a, _| a ^ 1)
    }

    /// Logical operands are unsigned, have exponent zero and
    /// contain only decimal digits 0 and 1. The operation is
    /// digitwise. A binary operation on the coefficient would
    /// instead act on its base-two representation.
    fn logic(&mut self, x: &Decimal, y: &Decimal, op: impl Fn(u8, u8) -> u8) -> Decimal {
        let digits = |v: &Decimal| -> Option<Vec<u8>> {
            if v.neg || v.exp != 0 || !v.is_finite() {
                return None;
            }
            v.to_string()
                .bytes()
                .rev()
                .map(|b| if b <= b'1' { Some(b - b'0') } else { None })
                .collect()
        };
        let (Some(a), Some(b)) = (digits(x), digits(y)) else {
            return self.invalid();
        };
        let v = (0..self.p)
            .rev()
            .map(|i| op(*a.get(i).unwrap_or(&0), *b.get(i).unwrap_or(&0)))
            .collect::<Vec<_>>();
        match crate::BigUint::from_radix_be(&v, 10) {
            Some(n) => n.into(),
            None => self.invalid(),
        }
    }
}
