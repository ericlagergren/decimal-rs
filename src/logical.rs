//! Comparisons and operations on logical operands.

use core::cmp::Ordering;

use crate::{BigUint, Coeff, Context, Decimal, Small, Status, coeff::ten};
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
        let valid = |v: &Decimal| !v.neg && v.exp == 0 && v.is_finite();
        if !valid(x) || !valid(y) {
            return self.invalid();
        }

        // Only invert produces ones in the implicit zero extension. Even
        // 39 ones fit in u128, and no u128 has more than 39 decimal digits.
        let extend = op(0, 0) != 0;
        if let (&Small(mut a), &Small(mut b)) = (&x.coeff, &y.coeff)
            && (!extend || self.p <= 39)
        {
            let mut result = 0;
            let mut place = 1;
            let mut i = 0;
            while a != 0 || b != 0 || (extend && i < self.p) {
                let (u, v) = ((a % 10) as u8, (b % 10) as u8);
                // Validate even the high digits discarded by precision.
                if u > 1 || v > 1 {
                    return self.invalid();
                }
                if i < self.p {
                    result += place * u128::from(op(u, v));
                }
                a /= 10;
                b /= 10;
                i += 1;
                if i < 39 {
                    place *= 10;
                }
            }
            return Decimal::from(result);
        }

        // Reuse the left operand's base-ten digits as the result. Align
        // at the units digit and validate both inputs before truncation.
        let digits = |c: &Coeff| match c {
            Small(n) => BigUint::from(*n).to_radix_le(10),
            Coeff::Large(n) => n.to_radix_le(10),
        };
        let mut a = digits(&x.coeff);
        let b = digits(&y.coeff);
        if a.iter().chain(&b).any(|&d| d > 1) {
            return self.invalid();
        }
        let width = if extend {
            self.p
        } else {
            self.p.min(a.len().max(b.len()))
        };
        a.resize(width, 0);
        for (u, v) in a.iter_mut().zip(b.into_iter().chain(core::iter::repeat(0))) {
            *u = op(*u, v);
        }
        a.reverse();
        match BigUint::from_radix_be(&a, 10) {
            Some(n) => n.into(),
            None => self.invalid(),
        }
    }
}
