//! Direct conversion from an exact ratio to a prescribed decimal quantum.

use super::Rational;
use crate::{
    BigUint, Context, ConversionError, Decimal, MAX_PRECISION, Rounding, Small, Status,
    bounded::{Value, Wide},
    coeff::fives,
};

impl Rational {
    /// Count the nonrepeating fractional digits and indicate whether the
    /// decimal expansion terminates. For a terminating expansion, the count
    /// is the minimum number of fractional places needed for exact storage.
    /// This inspects only the reduced denominator, without generating digits.
    ///
    /// ```
    /// use decimal::Rational;
    ///
    /// assert_eq!(Rational::new(1, 8)?.decimal_places(), (3, true));
    /// assert_eq!(Rational::new(1, 6)?.decimal_places(), (1, false));
    /// assert_eq!(Rational::new(1, 3)?.decimal_places(), (0, false));
    /// # Ok::<(), decimal::ConversionError>(())
    /// ```
    pub fn decimal_places(&self) -> (u64, bool) {
        if self.is_integer() {
            return (0, true);
        }
        // For a reduced denominator 2^a 5^b m, multiplying by 10^max(a,b)
        // leaves exactly m in the denominator, with gcd(m, 10) = 1.
        let mut d = self.denominator();
        let twos = d.trailing_zeros().unwrap_or(0);
        d >>= twos;
        let limit = d.bits() / 2;
        let count = fives(&mut d, limit);
        (twos.max(count), d == BigUint::from(1u8))
    }

    /// Whether this number has a finite decimal expansion, independent of
    /// the precision and exponent limits of a particular decimal type.
    pub fn is_terminating(&self) -> bool {
        self.decimal_places().1
    }

    /// Round once to a multiple of 10 raised to `-scale`. The result keeps
    /// the requested scale and the sign of a negative input rounded to zero.
    /// A nonzero discarded fraction raises both [`Status::INEXACT`] and
    /// [`Status::ROUNDED`]. An exact result raises neither.
    ///
    /// Use this when the destination specifies fractional places. For a
    /// precision in significant digits use [`Self::to_decimal`].
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] if the absolute scale or the
    /// number of digits in the rounded coefficient exceeds [`MAX_PRECISION`].
    ///
    /// ```
    /// use decimal::{Rational, Rounding, Status};
    ///
    /// let share = Rational::new(2, 3)?;
    /// let (cents, flags) = share.to_decimal_scale(2, Rounding::HalfEven)?;
    /// assert_eq!(cents.to_string(), "0.67");
    /// assert_eq!(flags, Status::INEXACT | Status::ROUNDED);
    /// # Ok::<(), decimal::ConversionError>(())
    /// ```
    pub fn to_decimal_scale(
        &self,
        scale: i64,
        mode: Rounding,
    ) -> Result<(Decimal, Status), ConversionError> {
        if scale.unsigned_abs() > MAX_PRECISION as u64 {
            return Err(ConversionError::Range);
        }
        let (n, d) = self.operands();
        if n.is_zero() {
            return Ok((Decimal::raw(false, Small(0), -scale), Status::EMPTY));
        }
        // The digit difference gives a lower bound on the quotient length.
        // Reject definite overflow before expanding a large positive scale.
        if n.precision() as i64 + scale - d.precision() as i64 > MAX_PRECISION as i64 {
            return Err(ConversionError::Range);
        }
        let (mut q, lost, half) = if scale < 0 {
            // Discard integer digits with the division remainder as a sticky
            // bit. This avoids expanding the denominator by 10^(-scale).
            let (q, r) = n.coeff.div_rem(&d.coeff);
            q.discard(-scale, r != Small(0))
        } else {
            let (q, r) = n.coeff.scaled_div(&d.coeff, scale as usize);
            (q, r != Small(0), r.add(&r).cmp(&d.coeff))
        };
        let mut flags = Status::EMPTY;
        if lost {
            flags = Status::INEXACT | Status::ROUNDED;
            if mode.increment(n.neg, q.last(), half) {
                q = q.add(&Small(1));
            }
        }
        if q.digits() > MAX_PRECISION {
            return Err(ConversionError::Range);
        }
        Ok((Decimal::raw(n.neg, q, -scale), flags))
    }

    /// Preserve a guard digit and the exact sticky bit for every bounded
    /// format. The largest coefficient, 2^255, has 77 decimal digits.
    /// Truncating the magnitude at 78 digits leaves every possible cut
    /// position and its first discarded digit intact. A nonzero remainder
    /// distinguishes a tie from an answer just above it. Never round this
    /// prefix to nearest or lose the tail before the destination chooses
    /// its scale, including subnormal and carry cases.
    pub(crate) fn bounded_quotient(&self) -> Result<Value, ConversionError> {
        let mut cx = Context {
            p: 78,
            rounding: Rounding::Down,
            ..Context::DEFAULT
        };
        let prefix = self.to_decimal(&mut cx);
        if !prefix.is_finite() || cx.status().intersects(Status::OVERFLOW | Status::UNDERFLOW) {
            return Err(ConversionError::Range);
        }
        let m = match prefix.coeff {
            Small(n) => Wide::from(n),
            c => Wide::try_from_le_slice(&c.big().to_bytes_le()).ok_or(ConversionError::Range)?,
        };
        Ok(Value {
            neg: prefix.neg,
            m,
            e: prefix.exp,
            tail: cx.status().contains(Status::INEXACT),
        })
    }
}
