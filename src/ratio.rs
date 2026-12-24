//! Exact fractions of native integers.

use core::{cmp::Ordering, fmt};

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConstOperand, ContinuedFraction,
    ConversionError, DecimalOperand, DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32,
    Fixed64, Fixed96, Fixed128, Fixed256, Kind, Numeric, Rounding, Scaled96, Scaled128, Scaled256,
    bounded::{
        Value,
        compact::{POW10, compact_digits},
        product_256,
    },
    decompose::{cancel, formats, ratio},
    fixed::signed,
    gcd::gcd,
    inspect::zeros,
    integer::extend,
    limbs,
    number::extended,
};

/// Low and high 128 bits.
type Pair = ([u64; 2], [u64; 2]);

/// An exact fraction with a signed 128-bit numerator and an unsigned 128-bit
/// denominator, always in lowest terms.
///
/// Use it when a calculation divides before its last step, so that only the
/// final conversion rounds. Every operation returns the exact result, or
/// [`ConversionError::Range`] if its lowest terms do not fit. Intermediate
/// products never cause that error. Nothing is approximated unless you call
/// [`Self::limit_denominator`].
///
/// ```
/// use decimal::{Fixed64, Ratio128, Rounding, d64};
///
/// // A bill at a 4.25% discount for 91 of 360 days.
/// let rate = Ratio128::try_from_exact(&"0.0425".parse::<d64>()?)?;
/// let discount = rate.checked_mul(Ratio128::new(91, 360)?)?;
/// let price = Ratio128::from_i128(100).checked_mul(Ratio128::ONE.checked_sub(discount)?)?;
/// assert_eq!(price.to_string(), "142453/1440");
/// let price = Fixed64::<6>::from_ratio_round(price, Rounding::HalfEven)?;
/// assert_eq!(price.to_string(), "98.925694");
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
#[must_use]
pub struct Ratio128 {
    /// Signed numerator, coprime to the denominator.
    n: i128,
    /// Positive denominator, which is one for zero.
    d: u128,
}

/// Divide exactly by a common factor, which is usually one.
const fn cut(n: u128, g: u128) -> u128 {
    if g == 1 { n } else { n / g }
}

/// Split a native integer into words.
const fn split(n: u128) -> [u64; 2] {
    [n as u64, (n >> 64) as u64]
}

/// Join two words.
const fn join([lo, hi]: [u64; 2]) -> u128 {
    lo as u128 | (hi as u128) << 64
}

/// Exact 256-bit product.
const fn product(a: u128, b: u128) -> Pair {
    limbs::mul(split(a), split(b))
}

/// Quotient and remainder from one native division.
const fn short(n: u128, d: u128) -> (u128, u128) {
    let q = n / d;
    (q, n - q * d)
}

/// Quotient and remainder. The divisor must exceed the high half.
const fn divide((lo, hi): Pair, d: u128) -> (u128, u128) {
    if limbs::is_zero(&hi) {
        return short(join(lo), d);
    }
    let z = limbs::divide((lo, hi), split(d));
    (join(z.quotient), join(z.rem) >> z.shift)
}

impl Ratio128 {
    /// Zero.
    pub const ZERO: Self = Self { n: 0, d: 1 };
    /// One.
    pub const ONE: Self = Self { n: 1, d: 1 };

    /// Reduce a fraction to lowest terms.
    ///
    /// # Errors
    ///
    /// Rejects a zero denominator.
    pub const fn new(numerator: i128, denominator: u128) -> Result<Self, ConversionError> {
        if denominator == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        let n = numerator.unsigned_abs();
        let g = gcd(n, denominator);
        Self::reduced(cut(n, g), cut(denominator, g), numerator < 0)
    }

    /// An integer.
    pub const fn from_i128(n: i128) -> Self {
        Self { n, d: 1 }
    }

    /// Signed numerator in lowest terms.
    pub const fn numerator(self) -> i128 {
        self.n
    }

    /// Positive denominator in lowest terms.
    pub const fn denominator(self) -> u128 {
        self.d
    }

    /// Attach the sign to coprime magnitudes.
    const fn reduced(n: u128, d: u128, neg: bool) -> Result<Self, ConversionError> {
        match signed(n, neg) {
            Ok(n) => Ok(Self { n, d }),
            Err(e) => Err(e),
        }
    }

    /// Exact conversion from any decimal type.
    ///
    /// # Errors
    ///
    /// Rejects infinities and NaNs, and values whose lowest terms do not fit.
    ///
    /// ```
    /// use decimal::{Fixed64, Ratio128};
    /// let x = Fixed64::<2>::from_raw(-125);
    /// assert_eq!(Ratio128::try_from_exact(&x)?, Ratio128::new(-5, 4)?);
    /// # Ok::<(), decimal::ConversionError>(())
    /// ```
    pub fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
        if let Some(v) = x.bounded() {
            return Self::from_kind(v.wide(), v.kind);
        }
        if let Some(v) = x.wide_word() {
            return Self::from_kind(v.wide(), v.kind);
        }
        if let Some(v) = extended(x) {
            return Self::from_value(v);
        }
        #[cfg(feature = "alloc")]
        {
            let (n, d) = x.as_decimal().to_ratio()?;
            match (i128::try_from(n), u128::try_from(d)) {
                (Ok(n), Ok(d)) => Ok(Self { n, d }),
                _ => Err(ConversionError::Range),
            }
        }
        #[cfg(not(feature = "alloc"))]
        {
            Err(ConversionError::Range)
        }
    }

    /// Exact conversion in constant expressions.
    ///
    /// # Errors
    ///
    /// As for [`Self::try_from_exact`].
    pub const fn const_from_exact(x: ConstOperand) -> Result<Self, ConversionError> {
        Self::from_kind(x.0.wide(), x.0.kind)
    }

    /// Reject special values.
    const fn from_kind(v: Value, kind: Kind) -> Result<Self, ConversionError> {
        if matches!(kind, Kind::Finite) {
            Self::from_value(v)
        } else {
            Err(ConversionError::NonFinite)
        }
    }

    /// Reduce a finite coefficient and exponent.
    const fn from_value(v: Value) -> Result<Self, ConversionError> {
        if let Some((n, d)) = cancel(v) {
            return Self::reduced(n, d, v.neg);
        }
        let (n, d) = match ratio(v) {
            Ok(z) => z,
            Err(e) => return Err(e),
        };
        Self::narrow(n, d)
    }

    /// Narrow a reduced pair with a positive denominator.
    const fn narrow(n: Fixed256<0>, d: Fixed256<0>) -> Result<Self, ConversionError> {
        let n = n.fields();
        match (n.m.into_limbs(), d.raw()) {
            ([a, b, 0, 0, ..], [c, d, 0, 0]) => Self::reduced(join([a, b]), join([c, d]), n.neg),
            _ => Err(ConversionError::Range),
        }
    }

    /// Exact sum.
    ///
    /// # Errors
    ///
    /// Rejects a result whose lowest terms do not fit.
    pub const fn checked_add(self, rhs: Self) -> Result<Self, ConversionError> {
        self.sum(rhs, false)
    }

    /// Exact difference.
    ///
    /// # Errors
    ///
    /// Rejects a result whose lowest terms do not fit.
    pub const fn checked_sub(self, rhs: Self) -> Result<Self, ConversionError> {
        self.sum(rhs, true)
    }

    /// Henrici's sum. With g = gcd(b, d), b = g x and d = g y, the result
    /// a/b ± c/d is t/(g x y) for t = a y ± c x. Only factors of g can
    /// cancel, so a second small GCD suffices, and none if g = 1.
    const fn sum(self, rhs: Self, subtract: bool) -> Result<Self, ConversionError> {
        let g = if self.d == rhs.d {
            self.d
        } else if self.d == 1 || rhs.d == 1 {
            1
        } else {
            gcd(self.d, rhs.d)
        };
        let (x, y) = (cut(self.d, g), cut(rhs.d, g));
        let (a, c) = (self.n.unsigned_abs(), rhs.n.unsigned_abs());
        let subtract = subtract ^ ((self.n < 0) != (rhs.n < 0));
        // Products of 63-bit factors and their sum fit one signed integer.
        let (t, neg) = if (a | c | x | y) >> 63 == 0 {
            let (p, q) = ((a * y) as i128, (c * x) as i128);
            let t = if subtract { p - q } else { p + q };
            ((split(t.unsigned_abs()), [0; 2]), t < 0)
        } else {
            // Each product is below 2^255.
            let (lo, hi, neg) = limbs::accumulate(product(a, y), product(c, x), subtract);
            ((lo, hi), neg)
        };
        let h = if g == 1 {
            1
        } else {
            let (lo, hi) = t;
            let hi = join(hi) % g;
            gcd(divide((lo, split(hi)), g).1, g)
        };
        if join(t.1) >= h {
            return Err(ConversionError::Range);
        }
        let n = if h == 1 { join(t.0) } else { divide(t, h).0 };
        match x.checked_mul(cut(rhs.d, h)) {
            Some(d) => Self::reduced(n, d, neg != (self.n < 0)),
            None => Err(ConversionError::Range),
        }
    }

    /// Exact product.
    ///
    /// # Errors
    ///
    /// Rejects a result whose lowest terms do not fit.
    pub const fn checked_mul(self, rhs: Self) -> Result<Self, ConversionError> {
        let neg = (self.n < 0) != (rhs.n < 0);
        Self::times(
            (self.n.unsigned_abs(), self.d),
            (rhs.n.unsigned_abs(), rhs.d),
            neg,
        )
    }

    /// Exact quotient.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor and a result whose lowest terms do not fit.
    pub const fn checked_div(self, rhs: Self) -> Result<Self, ConversionError> {
        if rhs.n == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        let neg = (self.n < 0) != (rhs.n < 0);
        Self::times(
            (self.n.unsigned_abs(), self.d),
            (rhs.d, rhs.n.unsigned_abs()),
            neg,
        )
    }

    /// Cancel across the two reduced operands before multiplying. The
    /// result is then already in lowest terms.
    const fn times(
        (a, b): (u128, u128),
        (c, d): (u128, u128),
        neg: bool,
    ) -> Result<Self, ConversionError> {
        let (g, h) = (gcd(a, d), gcd(c, b));
        match (
            cut(a, g).checked_mul(cut(c, h)),
            cut(b, h).checked_mul(cut(d, g)),
        ) {
            (Some(n), Some(d)) => Self::reduced(n, d, neg),
            _ => Err(ConversionError::Range),
        }
    }

    /// Exact negation.
    ///
    /// # Errors
    ///
    /// Rejects a numerator of `i128::MIN`.
    pub const fn checked_neg(self) -> Result<Self, ConversionError> {
        Self::reduced(self.n.unsigned_abs(), self.d, self.n >= 0)
    }

    /// Exact reciprocal.
    ///
    /// # Errors
    ///
    /// Rejects zero and a denominator that does not fit the numerator.
    pub const fn checked_recip(self) -> Result<Self, ConversionError> {
        if self.n == 0 {
            return Err(ConversionError::DivisionByZero);
        }
        Self::reduced(self.d, self.n.unsigned_abs(), self.n < 0)
    }

    /// Numerical order in constant expressions.
    pub const fn const_cmp(self, rhs: Self) -> Ordering {
        if (self.n < 0) != (rhs.n < 0) {
            return if self.n < 0 {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let (a, c) = (self.n.unsigned_abs(), rhs.n.unsigned_abs());
        let (less, equal) = if self.d == rhs.d {
            (a < c, a == c)
        } else if (a | c | self.d | rhs.d) >> 64 == 0 {
            // Unequal denominators in lowest terms exclude equality.
            (a * rhs.d < c * self.d, false)
        } else {
            let y = product(c, self.d);
            (limbs::less(product(a, rhs.d), &y), false)
        };
        if equal {
            Ordering::Equal
        } else if less != (self.n < 0) {
            Ordering::Less
        } else {
            Ordering::Greater
        }
    }

    /// The closest fraction with a denominator in `1..=max`. This is the only
    /// method that approximates. Ties prefer the smaller denominator, then
    /// the smaller numerator.
    ///
    /// # Errors
    ///
    /// Rejects a zero bound.
    ///
    /// ```
    /// use decimal::Ratio128;
    /// let x = Ratio128::new(3_141_592_653_589_793, 1_000_000_000_000_000)?;
    /// assert_eq!(x.limit_denominator(1000)?, Ratio128::new(355, 113)?);
    /// # Ok::<(), decimal::ConversionError>(())
    /// ```
    pub const fn limit_denominator(self, max: u64) -> Result<Self, ConversionError> {
        if max == 0 {
            return Err(ConversionError::Invalid);
        }
        if self.d <= max as u128 {
            return Ok(self);
        }
        let [lo, hi] = split(self.d);
        let terms = ContinuedFraction::from_ratio(
            Fixed256::from_i128(self.n),
            Fixed256::from_raw([lo, hi, 0, 0]),
        );
        let (n, d) = match terms {
            Ok(terms) => match terms.limit_denominator(max) {
                Ok(z) => z,
                Err(e) => return Err(e),
            },
            Err(e) => return Err(e),
        };
        Self::narrow(n, d)
    }

    /// Long division in base 10^38. Stop after the given number of decimal
    /// places, or once the quotient has at least the given number of digits.
    /// An exact quotient keeps the exponent closest to zero.
    const fn quotient(self, places: i64, digits: i64) -> Value {
        let n = self.n.unsigned_abs();
        if n == 0 {
            return Value::new(false, extend(0), 0);
        }
        // A shift by k gives a quotient of k + len(n) - len(d) digits or one
        // more.
        let mut left = digits + compact_digits(self.d) as i64 - compact_digits(n) as i64;
        if left > places {
            left = places;
        }
        let (mut q, mut r, mut e) = (0, n, 0);
        if left > 0 && left <= 38 {
            #[expect(clippy::indexing_slicing, reason = "checked above")]
            let ten = POW10[left as usize];
            // Most quotients need only one native division.
            if let Some(n) = n.checked_mul(ten) {
                (q, r) = short(n, self.d);
                e = -left;
                left = 0;
            }
        }
        if e == 0 {
            (q, r) = short(n, self.d);
        }
        let mut m = extend(q);
        while left > 0 && r != 0 {
            let step = if left > 38 { 38 } else { left };
            #[expect(clippy::indexing_slicing, reason = "a step has at most 38 digits")]
            let ten = POW10[step as usize];
            let (next, rem) = divide(product(r, ten), self.d);
            m = if m.bit_len() == 0 {
                extend(next)
            } else {
                product_256(m, extend(ten)).wrapping_add(extend(next))
            };
            r = rem;
            left -= step;
            e -= step;
        }
        let v = Value {
            m,
            e,
            neg: self.n < 0,
            tail: r != 0,
        };
        if r != 0 || e == 0 {
            return v;
        }
        let zeros = zeros(m) as i64;
        let shift = if zeros > -e { -e } else { zeros };
        Value::new(v.neg, v.cut(shift).0, e + shift)
    }
}

impl Default for Ratio128 {
    fn default() -> Self {
        Self::ZERO
    }
}

impl Ord for Ratio128 {
    fn cmp(&self, rhs: &Self) -> Ordering {
        self.const_cmp(*rhs)
    }
}

impl PartialOrd for Ratio128 {
    fn partial_cmp(&self, rhs: &Self) -> Option<Ordering> {
        Some(self.cmp(rhs))
    }
}

/// Integers that always fit the numerator.
macro_rules! integers {
    ($($t:ty),*) => {$(
        impl From<$t> for Ratio128 {
            fn from(n: $t) -> Self {
                Self::from_i128(n.into())
            }
        }
    )*};
}
integers!(i8, i16, i32, i64, i128, u8, u16, u32, u64);

/// The numerator alone for an integer, otherwise `n/d`.
impl fmt::Display for Ratio128 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.d == 1 {
            write!(f, "{}", self.n)
        } else {
            write!(f, "{}/{}", self.n, self.d)
        }
    }
}

/// Enough places to round once at each destination. A quotient with more
/// digits than the coefficient can hold is out of range whatever follows.
macro_rules! rounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Round an exact fraction once to this destination.
            ///
            /// # Errors
            ///
            /// Fixed-point formats reject overflow.
            pub const fn from_ratio_round(x: Ratio128, mode: Rounding) -> Result<Self, ConversionError> {
                let v = x.quotient(rounded!(@places $kind $(, $($s),+)?), rounded!(@digits $kind, $t));
                rounded!(@round $kind, v, mode)
            }
        }
    };
    (@places fixed, $p:ident, $s:ident) => { rounded!(@places fixed, $s) };
    (@places fixed, $s:ident) => { $s as i64 + 1 };
    (@places $kind:ident) => { i64::MAX };
    (@digits ieee, $t:ident) => { Self::DIGITS as i64 + 1 };
    (@digits $kind:ident, Fixed256) => { 78 };
    (@digits $kind:ident, Scaled256) => { 78 };
    (@digits $kind:ident, Numeric) => { 78 };
    (@digits $kind:ident, $t:ident) => { 40 };
    (@round ieee, $v:ident, $mode:ident) => { Ok(Self::reduction_round($v, $mode).0) };
    (@round $kind:ident, $v:ident, $mode:ident) => { Self::fit($v, Some($mode)) };
}
formats!(rounded);
