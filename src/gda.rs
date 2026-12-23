//! General Decimal Arithmetic operations on the IEEE words that have no
//! IEEE kernel of their own. Together with the forwarding methods on
//! [`InterchangeContext`] these need neither an allocator nor `Decimal`.

use core::cmp::Ordering;

use crate::{
    DecimalDivRem, DecimalInterchange, InterchangeContext, Kind, Status,
    bounded::{Wide, div_small, ten},
    interchange::Fields,
};

/// Conditions raised by every result that underflows.
const UNDERFLOW: Status =
    Status(Status::UNDERFLOW.0 | Status::SUBNORMAL.0 | Status::INEXACT.0 | Status::ROUNDED.0);

/// Return a small signed integer at exponent zero.
fn integer<T: DecimalInterchange>(n: i64) -> T {
    T::pack(Fields::finite(n < 0, n.unsigned_abs().into(), 0))
}

/// Replace the coefficient, keeping the sign and quantum.
fn with_coefficient<T: DecimalInterchange>(x: Fields, m: Wide) -> T {
    let [a, b, c, d, ..] = m.into_limbs();
    let coeff = crate::Bits256::from_limbs([a, b, c, d]);
    T::pack(Fields { coeff, ..x })
}

/// Read a count with exponent zero and a magnitude of at most the limit.
fn count(y: Fields, limit: i64) -> Option<i64> {
    if y.kind != Kind::Finite || y.exp != 0 {
        return None;
    }
    let n = i64::try_from(y.coeff).ok().filter(|n| *n <= limit)?;
    Some(if y.neg { -n } else { n })
}

/// Validate the sign, exponent and digits of a logical operand.
fn logical(x: Fields) -> Option<Wide> {
    if x.kind != Kind::Finite || x.neg || x.exp != 0 {
        return None;
    }
    let mut rest = x.wide().m;
    while !rest.is_zero() {
        let (q, digit) = div_small(rest, 10);
        if digit > 1 {
            return None;
        }
        rest = q;
    }
    Some(x.wide().m)
}

/// Operations from the General Decimal Arithmetic specification. NaN
/// operands propagate as in arithmetic and signaling NaNs raise
/// [`Status::INVALID_OPERATION`].
impl InterchangeContext {
    /// Record an invalid operation and return a quiet NaN.
    fn invalid<T: DecimalInterchange>(&mut self, detail: Status) -> T {
        self.raise(detail | Status::INVALID_OPERATION);
        T::NAN
    }

    /// Quiet the first signaling NaN, falling back to the first quiet NaN.
    fn nan<T: DecimalInterchange>(&mut self, args: &[T]) -> Option<T> {
        let x = args
            .iter()
            .find(|x| x.is_signaling())
            .or_else(|| args.iter().find(|x| x.is_nan()))?;
        if x.is_signaling() {
            self.raise(Status::INVALID_OPERATION);
        }
        Some(T::pack(Fields {
            kind: Kind::Quiet,
            ..x.unpack()
        }))
    }

    /// Return an operand already in this format as an arithmetic result.
    fn deliver<T: DecimalInterchange>(&mut self, x: T) -> T {
        if x.is_subnormal() {
            self.raise(Status::SUBNORMAL);
        }
        x.canonical()
    }

    /// Convert a numeric string (to-number), rounding once. Malformed input
    /// returns a quiet NaN and raises [`Status::CONVERSION_SYNTAX`] with
    /// [`Status::INVALID_OPERATION`].
    ///
    /// ```
    /// use decimal::{Bid64, InterchangeContext, Status};
    /// let mut cx = InterchangeContext::default();
    /// assert!(cx.parse::<Bid64>("1E+999999999999999999999").is_infinite());
    /// assert!(cx.clear_status().contains(Status::OVERFLOW));
    /// assert!(cx.parse::<Bid64>("ten").is_nan());
    /// assert!(cx.status().contains(Status::INVALID_OPERATION));
    /// ```
    pub fn parse<T: DecimalInterchange>(&mut self, s: &str) -> T {
        match T::parse_round(s, self.rounding) {
            Ok(z) => self.record(z),
            Err(_) => self.invalid(Status::CONVERSION_SYNTAX),
        }
    }

    /// Unary plus. Negative zero becomes positive except when rounding
    /// toward negative infinity.
    pub fn plus<T: DecimalInterchange>(&mut self, x: T) -> T {
        let zero = T::pack(Fields::finite(false, 0, x.unpack().exp));
        self.add(zero, x)
    }

    /// Unary minus, computed as zero minus the operand.
    pub fn minus<T: DecimalInterchange>(&mut self, x: T) -> T {
        let zero = T::pack(Fields::finite(false, 0, x.unpack().exp));
        self.sub(zero, x)
    }

    /// Absolute value, with the conditions of [`Self::plus`].
    pub fn abs<T: DecimalInterchange>(&mut self, x: T) -> T {
        if x.is_sign_negative() && !x.is_nan() {
            self.minus(x)
        } else {
            self.plus(x)
        }
    }

    /// Remove trailing zeros, up to the largest exponent of the format.
    /// Every zero becomes a zero of the same sign at exponent zero.
    pub fn reduce<T: DecimalInterchange>(&mut self, x: T) -> T {
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_infinite() {
            return x.canonical();
        }
        if x.is_zero() {
            return T::pack(Fields::finite(x.is_sign_negative(), 0, 0));
        }
        let mut v = self.deliver(x).unpack();
        let mut m = v.wide().m;
        while v.exp < T::EMAX + 1 - T::DIGITS as i64 {
            let (q, 0) = div_small(m, 10) else { break };
            m = q;
            v.exp += 1;
        }
        with_coefficient(v, m)
    }

    /// Numerical comparison returning −1, 0 or 1, or a NaN if unordered.
    pub fn compare<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        integer(x.partial_cmp(&y).unwrap_or(Ordering::Equal) as i64)
    }

    /// As [`Self::compare`], but every NaN raises invalid operation.
    pub fn compare_signal<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        if x.is_nan() || y.is_nan() {
            self.raise(Status::INVALID_OPERATION);
        }
        self.compare(x, y)
    }

    /// Larger number, ignoring a single quiet NaN.
    pub fn max<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        self.select(x, y, true, false)
    }

    /// Smaller number, ignoring a single quiet NaN.
    pub fn min<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        self.select(x, y, false, false)
    }

    /// Larger magnitude, using [`Self::max`] to break ties.
    pub fn max_mag<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        self.select(x, y, true, true)
    }

    /// Smaller magnitude, using [`Self::min`] to break ties.
    pub fn min_mag<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        self.select(x, y, false, true)
    }

    /// Choose an extremum. The total order breaks numerical ties by sign
    /// and then by quantum.
    fn select<T: DecimalInterchange>(&mut self, x: T, y: T, max: bool, mag: bool) -> T {
        if x.is_signaling() || y.is_signaling() || (x.is_nan() && y.is_nan()) {
            return self.nan(&[x, y]).unwrap_or(T::NAN);
        }
        if x.is_nan() {
            return self.deliver(y);
        }
        if y.is_nan() {
            return self.deliver(x);
        }
        let magnitude = |v: T| Fields {
            neg: false,
            ..v.unpack()
        };
        let mut order = Ordering::Equal;
        if mag {
            order = magnitude(x).compare(magnitude(y)).unwrap_or(order);
        }
        let order = order.then_with(|| x.total_cmp(&y));
        self.deliver(if order.is_gt() == max { x } else { y })
    }

    /// Integer part of the quotient, at exponent zero. Raises
    /// [`Status::DIVISION_IMPOSSIBLE`] when it needs more digits than the
    /// format provides.
    pub fn div_int<T: DecimalInterchange + DecimalDivRem>(&mut self, x: T, y: T) -> T {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let neg = x.is_sign_negative() != y.is_sign_negative();
        if x.is_infinite() {
            return if y.is_infinite() {
                self.invalid(Status::EMPTY)
            } else {
                T::pack(Fields::special(neg, Kind::Infinite))
            };
        }
        if y.is_infinite() {
            return T::pack(Fields::finite(neg, 0, 0));
        }
        if y.is_zero() {
            if x.is_zero() {
                return self.invalid(Status::DIVISION_UNDEFINED);
            }
            self.raise(Status::DIVISION_BY_ZERO);
            return T::pack(Fields::special(neg, Kind::Infinite));
        }
        x.try_div_int(&y)
            .unwrap_or_else(|_| self.invalid(Status::DIVISION_IMPOSSIBLE))
    }

    /// Remainder from the nearest integer quotient, ties to even. Raises
    /// [`Status::DIVISION_IMPOSSIBLE`] when that quotient needs more digits
    /// than the format provides. [`DecimalDivRem::try_rem_near`] is the IEEE
    /// 754 operation, which is defined for every quotient.
    pub fn rem_near<T: DecimalInterchange + DecimalDivRem>(&mut self, x: T, y: T) -> T {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        if x.is_infinite() {
            return self.invalid(Status::EMPTY);
        }
        if y.is_infinite() {
            return self.deliver(x);
        }
        if y.is_zero() {
            return self.invalid(if x.is_zero() {
                Status::DIVISION_UNDEFINED
            } else {
                Status::EMPTY
            });
        }
        // The nearest quotient fits whenever the truncated one does. Rounding
        // up to 10^p would need c·10^k/d within half a unit of 10^p. Then
        // 10^k ≤ d/2, while c < 10^p forces d ≤ 10^k.
        let (Ok(_), Ok(r)) = (x.try_div_int(&y), x.try_rem_near(&y)) else {
            return self.invalid(Status::DIVISION_IMPOSSIBLE);
        };
        self.deliver(r)
    }

    /// Round to an integer without raising Inexact or Rounded.
    pub fn integral_value<T: DecimalInterchange>(&mut self, x: T) -> T {
        let (z, flags) = x.round_to_int(self.rounding);
        self.raise(flags & !(Status::ROUNDED | Status::INEXACT));
        z
    }

    /// Quantize to the exponent of the second operand. Two infinities return
    /// the first. A single infinity is invalid.
    pub fn quantize_like<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        if y.is_infinite() {
            return if x.is_infinite() {
                x.canonical()
            } else {
                self.invalid(Status::EMPTY)
            };
        }
        self.quantize(x, -y.unpack().exp)
    }

    /// Add a decimal integer to the exponent. The second operand must have
    /// exponent zero and lie within ±2 × (`EMAX` + `DIGITS`). Use
    /// [`Self::scaleb`] to scale by an unrestricted native integer.
    pub fn scaleb_like<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let limit = 2 * (T::EMAX + T::DIGITS as i64);
        match count(y.unpack(), limit).and_then(|n| i32::try_from(n).ok()) {
            Some(n) => self.scaleb(x, n),
            None => self.invalid(Status::EMPTY),
        }
    }

    /// Adjusted exponent as a decimal integer. Zero gives negative infinity
    /// and raises [`Status::DIVISION_BY_ZERO`].
    pub fn logb<T: DecimalInterchange>(&mut self, x: T) -> T {
        if let Some(n) = self.nan(&[x]) {
            return n;
        }
        if x.is_infinite() {
            return T::INFINITY;
        }
        if x.is_zero() {
            self.raise(Status::DIVISION_BY_ZERO);
            return T::NEG_INFINITY;
        }
        integer(x.adjusted())
    }

    /// Shift the coefficient left for a positive count and right for a
    /// negative count, discarding digits that leave the format.
    pub fn shift<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        self.move_digits(x, y, false)
    }

    /// Rotate a coefficient as wide as the format by a signed count.
    pub fn rotate<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        self.move_digits(x, y, true)
    }

    /// Split the coefficient at the count and reassemble the two parts.
    fn move_digits<T: DecimalInterchange>(&mut self, x: T, y: T, rotate: bool) -> T {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let p = T::DIGITS as i64;
        let Some(n) = count(y.unpack(), p) else {
            return self.invalid(Status::EMPTY);
        };
        if x.is_infinite() {
            return x.canonical();
        }
        let v = x.unpack();
        let m = v.wide().m;
        if n < 0 && !rotate {
            return with_coefficient(v, m / ten(n.unsigned_abs() as usize));
        }
        let left = if n < 0 { n + p } else { n } as usize;
        let (high, low) = m.div_rem(ten(T::DIGITS - left));
        let shifted = low * ten(left);
        with_coefficient(v, if rotate { shifted + high } else { shifted })
    }

    /// Digitwise AND of operands containing only the digits 0 and 1.
    pub fn and<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        self.logic(x, y, |a, b| a & b)
    }

    /// Digitwise inclusive OR.
    pub fn or<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        self.logic(x, y, |a, b| a | b)
    }

    /// Digitwise exclusive OR.
    pub fn xor<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        self.logic(x, y, |a, b| a ^ b)
    }

    /// Invert every logical digit across the full precision.
    pub fn invert<T: DecimalInterchange>(&mut self, x: T) -> T {
        self.logic(x, T::ZERO, |a, _| a ^ 1)
    }

    /// Combine corresponding digits. Signed, scaled, nonfinite and
    /// nonbinary operands are all invalid.
    fn logic<T: DecimalInterchange>(&mut self, x: T, y: T, op: impl Fn(u64, u64) -> u64) -> T {
        let (Some(mut a), Some(mut b)) = (logical(x.unpack()), logical(y.unpack())) else {
            return self.invalid(Status::EMPTY);
        };
        let mut z = Wide::ZERO;
        for i in 0..T::DIGITS {
            let (rest_a, digit_a) = div_small(a, 10);
            let (rest_b, digit_b) = div_small(b, 10);
            if op(digit_a, digit_b) != 0 {
                z += ten(i);
            }
            (a, b) = (rest_a, rest_b);
        }
        with_coefficient(Fields::finite(false, 0, 0), z)
    }

    /// Next representable number toward positive infinity. Raises no flags
    /// for a number.
    pub fn next_plus<T: DecimalInterchange>(&mut self, x: T) -> T {
        self.nan(&[x]).unwrap_or_else(|| x.next_up())
    }

    /// Next representable number toward negative infinity. Raises no flags
    /// for a number.
    pub fn next_minus<T: DecimalInterchange>(&mut self, x: T) -> T {
        self.nan(&[x]).unwrap_or_else(|| x.next_down())
    }

    /// Advance one representable value toward the second operand. Unlike the
    /// other neighbors, this raises the conditions of adding an infinitesimal.
    pub fn next_toward<T: DecimalInterchange>(&mut self, x: T, y: T) -> T {
        if let Some(n) = self.nan(&[x, y]) {
            return n;
        }
        let z = x.next_toward(&y);
        if x == y {
            return z;
        }
        if z.is_infinite() {
            self.raise(Status::OVERFLOW | Status::INEXACT | Status::ROUNDED);
        } else if z.is_zero() {
            self.raise(UNDERFLOW | Status::CLAMPED);
        } else if z.is_subnormal() {
            self.raise(UNDERFLOW);
        }
        z
    }

    /// The radix, ten, in the requested format.
    pub fn radix<T: DecimalInterchange>(&self) -> T {
        integer(10)
    }
}
