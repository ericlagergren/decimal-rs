//! Exact division of finite decimal values with an integral quotient.

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
    bounded::{POWERS, Value, Wide, greater, product_256},
    limbs::{self, Limbs, Tables, Term, is_zero, pair, unpair, word},
};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal, Status};

/// Truncating quotient and signed residual before destination checks.
/// A too-large integral quotient need not invalidate the residual.
pub(crate) const fn truncating(a: Value, b: Value) -> Pair<Value> {
    split(a, b, Rule::Trunc)
}

impl Value {
    /// Quotient with at least p digits and a sticky tail, for nonzero
    /// four-word inputs.
    /// Append at most 19 digits to the remainder at a time. Each numerator
    /// is below 2^255 * 10^19. The quotient has at most p+2 digits (p <= 77).
    pub(crate) const fn guarded_quotient(a: Self, b: Self, p: i64) -> Self {
        use crate::bounded::{digits, div_small, mul_digit};
        let (mut q, mut r) = divide(a.m, b.m);
        let mut places = p + 1 + digits(b.m) - digits(a.m);
        let preferred = a.e - b.e;
        let mut e = preferred;
        while places > 0 && r.bit_len() != 0 {
            let n = if places > 19 { 19 } else { places };
            let factor = 10u64.pow(n as u32);
            let (next, rem) = divide(mul_digit(r, factor), b.m);
            q = mul_digit(q, factor).wrapping_add(next);
            r = rem;
            places -= n;
            e -= n;
        }
        if r.bit_len() == 0 {
            while e < preferred {
                let (short, rem) = div_small(q, 10);
                if rem != 0 {
                    break;
                }
                q = short;
                e += 1;
            }
        }
        Self {
            m: q,
            neg: a.neg ^ b.neg,
            e,
            tail: r.bit_len() != 0,
        }
    }
}

/// How to choose the integer quotient when there is a remainder.
#[derive(Clone, Copy)]
enum Rule {
    /// Toward zero.
    Trunc,
    /// Choose a nonnegative residual.
    Euclid,
    /// Toward negative infinity.
    Floor,
    /// Toward positive infinity.
    Ceil,
    /// Nearest, ties to even.
    Near,
}

/// Errors in the unused component must not hide a representable answer.
type Pair<T> = (Result<T, ConversionError>, Result<T, ConversionError>);

/// Short inputs can use the processor's native division instructions.
pub(crate) const fn short(x: Wide) -> u128 {
    let [a, b, ..] = x.into_limbs();
    a as u128 | ((b as u128) << 64)
}

/// Widen a native unsigned integer.
pub(crate) const fn extend(n: u128) -> Wide {
    Wide::from_limbs([n as u64, (n >> 64) as u64, 0, 0, 0, 0, 0, 0])
}

/// Quotient and remainder for a nonzero divisor.
pub(crate) const fn divide(n: Wide, d: Wide) -> (Wide, Wide) {
    if greater(d, n) {
        return (Wide::ZERO, n);
    }
    if n.bit_len() <= 128 {
        let (a, b) = (short(n), short(d));
        return (extend(a / b), extend(a % b));
    }
    // After the n < d check, equal widths imply d <= n < 2d.
    let gap = n.bit_len() - d.bit_len();
    if gap == 0 {
        return (Wide::ONE, n.wrapping_sub(d));
    }
    let [a, b, c, e, f, g, h, i] = n.into_limbs();
    if let [w, x, y, z, 0, 0, 0, 0] = d.into_limbs() {
        // Reduce the high half first, then divide by the same four limbs.
        let (d, lo, hi) = ([w, x, y, z], [a, b, c, e], [f, g, h, i]);
        let (high, hi) = if limbs::sub(hi, d, false).1 {
            ([0; 4], hi)
        } else {
            let z = limbs::divide((hi, [0; 4]), d);
            (z.quotient, limbs::unshift(z.rem, z.shift))
        };
        let z = limbs::divide((lo, hi), d);
        let [a, b, c, e] = z.quotient;
        let [f, g, h, i] = high;
        let q = Wide::from_limbs([a, b, c, e, f, g, h, i]);
        let [a, b, c, e] = limbs::unshift(z.rem, z.shift);
        return (q, Wide::from_limbs([a, b, c, e, 0, 0, 0, 0]));
    }
    // A few shift/subtract steps cost less than normalizing an
    // eight-word divisor. Cap the loop for longer quotients.
    if gap < 12 {
        return subtract(n, d, gap + 1);
    }
    divide_large(n, d)
}

/// A zero high half is strictly below the nonzero divisor. Keep the
/// larger normalization workspace out of the common four-word frame.
#[inline(never)]
const fn divide_large(n: Wide, d: Wide) -> (Wide, Wide) {
    let z = limbs::divide((n.into_limbs(), [0; 8]), d.into_limbs());
    (
        Wide::from_limbs(z.quotient),
        Wide::from_limbs(limbs::unshift(z.rem, z.shift)),
    )
}

/// Divide by more than four limbs, for a quotient below 2^256. Subtract the
/// divisor starting at the most significant quotient bit. Before each step
/// the residual is less than twice the shifted divisor.
const fn subtract(mut n: Wide, d: Wide, mut i: usize) -> (Wide, Wide) {
    let mut q = Wide::ZERO;
    while i > 0 {
        i -= 1;
        if let Some(rest) = n.checked_sub(d.wrapping_shl(i)) {
            n = rest;
            q.set_bit(i, true);
        }
    }
    (q, n)
}

/// Compute residue modulo twice the divisor to recover quotient parity.
/// This takes at most 32 squarings even across the full i32 scale span.
const fn residue(mut n: Wide, mut shift: u32, d: Wide) -> (bool, Wide) {
    let modulus = d.wrapping_add(d);
    let mut p = extend(10);
    while shift > 0 {
        if shift & 1 != 0 {
            n = divide(product_256(n, p), modulus).1;
        }
        shift >>= 1;
        if shift != 0 {
            p = divide(product_256(p, p), modulus).1;
        }
    }
    match n.checked_sub(d) {
        Some(r) => (true, r),
        None => (false, n),
    }
}

/// Expansion is requested only when the result has at most 154 digits.
/// A shift larger than 77 is split into factors that each fit four limbs.
#[expect(
    clippy::indexing_slicing,
    reason = "expanded coefficients have at most 154 digits"
)]
const fn expand(m: Wide, shift: i64) -> Wide {
    if shift == 0 {
        m
    } else if shift <= 77 {
        product_256(m, POWERS[shift as usize])
    } else {
        product_256(product_256(m, POWERS[(shift - 77) as usize]), POWERS[77])
    }
}

/// Whether a number fits a native integer.
const fn is_pair<const N: usize>(a: &[u64; N]) -> bool {
    limbs::bits(a) <= 128
}

/// Quotient and remainder of N-limb terms, as in [`split`]. The quotient has
/// exponent zero. None for a zero operand, or if the aligned divisor or the
/// quotient exceeds N limbs.
#[cfg_attr(not(debug_assertions), inline(always))]
#[expect(clippy::indexing_slicing, reason = "the gap is within the table")]
const fn split_limbs<const N: usize>(
    a: Term<N>,
    b: Term<N>,
    rule: Rule,
) -> Option<(Term<N>, Term<N>)>
where
    Limbs: Tables<N>,
{
    let gap = a.2 - b.2;
    let k = gap.unsigned_abs();
    if is_zero(&a.1) || is_zero(&b.1) || k >= Limbs::DIVISORS.len() as u64 {
        return None;
    }
    let (mut n, mut d) = ((a.1, [0; N]), b.1);
    if gap > 0 {
        n = limbs::mul(n.0, Limbs::DIVISORS[k as usize].power);
    } else if gap < 0 {
        let (m, over) = limbs::mul(d, Limbs::DIVISORS[k as usize].power);
        if !is_zero(&over) {
            return None;
        }
        d = m;
    }
    // Machine division is faster for native integers.
    let (q, r) = if N == 1 && is_zero(&n.1) {
        let (n, d) = (n.0[0], d[0]);
        (word(n / d), word(n % d))
    } else if N > 1 && is_zero(&n.1) && is_pair(&n.0) && is_pair(&d) {
        let (n, d) = (pair(n.0), pair(d));
        let q = n / d;
        (unpair(q), unpair(n - q * d))
    } else {
        if !limbs::sub(n.1, d, false).1 {
            return None;
        }
        let z = limbs::divide(n, d);
        (z.quotient, limbs::unshift(z.rem, z.shift))
    };
    let neg = a.0 ^ b.0;
    let complement = limbs::sub(d, r, false).0;
    let up = !is_zero(&r)
        && match rule {
            Rule::Trunc => false,
            Rule::Euclid => a.0,
            Rule::Floor => neg,
            Rule::Ceil => !neg,
            Rule::Near => {
                let more = limbs::sub(complement, r, false).1;
                let less = limbs::sub(r, complement, false).1;
                more || (!less && q[0] & 1 != 0)
            }
        };
    let (q, over) = limbs::add(q, [0; N], up);
    if over {
        return None;
    }
    let r = limbs::select(up, complement, r);
    let e = if gap < 0 { a.2 } else { b.2 };
    Some(((neg, q, 0), (a.0 ^ up, r, e)))
}

/// Divide one pair of nonzero finite magnitudes and adjust the sign of
/// the residual when moving to the next integer away from zero.
const fn split(a: Value, b: Value, rule: Rule) -> Pair<Value> {
    use ConversionError::{DivisionByZero, Inexact, Range};
    if b.exact_zero() {
        return (Err(DivisionByZero), Err(DivisionByZero));
    }
    let neg = a.neg ^ b.neg;
    let gap = a.e - b.e;
    let e = if gap < 0 { a.e } else { b.e };
    if a.exact_zero() {
        return (
            Ok(Value::new(neg, Wide::ZERO, 0)),
            Ok(Value::new(a.neg, Wide::ZERO, e)),
        );
    }
    // When the expanded dividend has more than 154 digits, even a
    // 77-digit divisor cannot yield a quotient that fits at scale zero.
    // When the divisor does, the quotient is zero. The complement of
    // any nonzero dividend cannot fit even after stripping trailing zeros.
    let (q, odd, r, d) = if gap > 0 && a.adjusted() - b.e >= 154 {
        let (odd, r) = residue(a.m, gap as u32, b.m);
        (None, odd, r, b.m)
    } else if gap < 0 && b.adjusted() - a.e >= 154 {
        (Some(Wide::ZERO), false, a.m, Wide::ZERO)
    } else {
        let n = if gap > 0 { expand(a.m, gap) } else { a.m };
        let d = if gap < 0 { expand(b.m, -gap) } else { b.m };
        let (q, r) = divide(n, d);
        (Some(q), q.bit(0), r, d)
    };
    let huge = d.bit_len() == 0;
    let complement = d.wrapping_sub(r);
    let bump = r.bit_len() != 0
        && match rule {
            Rule::Trunc => false,
            Rule::Euclid => a.neg,
            Rule::Floor => neg,
            Rule::Ceil => !neg,
            Rule::Near => !huge && (greater(r, complement) || (odd && !greater(complement, r))),
        };
    let q = match q {
        Some(q) => Ok(Value::new(
            neg,
            if bump { q.wrapping_add(Wide::ONE) } else { q },
            0,
        )),
        None => Err(Range),
    };
    let r = if bump && huge {
        Err(Inexact)
    } else {
        Ok(Value::new(
            a.neg ^ bump,
            if bump { complement } else { r },
            e,
        ))
    };
    (q, r)
}

/// The fixed-scale quotient has the operand scale. For IEEE and runtime
/// scales the integer coefficient must fit at exponent zero. The remainder
/// is always exact. When requesting just one output the other may overflow.
///
/// ```
/// use decimal::{DecimalDivRem, Fixed64};
/// type Cents = Fixed64<2>;
/// let amount = Cents::from_raw(-101);
/// let unit = Cents::from_raw(25);
/// let (q, r) = amount.try_div_rem_euclid(&unit)?;
/// assert_eq!((q.raw(), r.raw()), (-500, 24));
/// # Ok::<(), decimal::ConversionError>(())
/// ```
pub trait DecimalDivRem: Sized {
    /// Truncate the quotient toward zero and return the signed remainder.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values, zero divisors and unrepresentable outputs.
    fn try_div_rem(&self, rhs: &Self) -> Result<(Self, Self), ConversionError>;
    /// Choose the quotient that gives a nonnegative remainder.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values, zero divisors and unrepresentable outputs.
    fn try_div_rem_euclid(&self, rhs: &Self) -> Result<(Self, Self), ConversionError>;
    /// Integer quotient truncated toward zero.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values, zero divisors and unrepresentable quotients.
    fn try_div_int(&self, rhs: &Self) -> Result<Self, ConversionError>;
    /// Integer quotient rounded toward negative infinity.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values, zero divisors and unrepresentable quotients.
    fn try_div_floor(&self, rhs: &Self) -> Result<Self, ConversionError>;
    /// Integer quotient rounded toward positive infinity.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values, zero divisors and unrepresentable quotients.
    fn try_div_ceil(&self, rhs: &Self) -> Result<Self, ConversionError>;
    /// Integer quotient for Euclidean division.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values, zero divisors and unrepresentable quotients.
    fn try_div_euclid(&self, rhs: &Self) -> Result<Self, ConversionError>;
    /// Exact nonnegative remainder strictly below the divisor magnitude.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values, zero divisors and unrepresentable remainders.
    fn try_rem_euclid(&self, rhs: &Self) -> Result<Self, ConversionError>;
    /// Remainder from the nearest integer quotient, ties to even.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values, zero divisors and unrepresentable remainders.
    fn try_rem_near(&self, rhs: &Self) -> Result<Self, ConversionError>;
    /// Whether division by a nonzero operand leaves no remainder.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values, zero divisors and exhausted work budgets.
    fn try_is_multiple_of(&self, rhs: &Self) -> Result<bool, ConversionError>;
}

/// Native entry points and borrowed generic dispatch share the same pair.
macro_rules! api {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $($qual:ident)?; [$($ref:tt)?] [$($deref:tt)?]) => {
        impl$(<$(const $s: i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Return the truncated quotient and signed remainder.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and unrepresentable outputs.
            pub $($qual)? fn checked_div_rem($($ref)? self, rhs: $($ref)? Self) -> Result<(Self, Self), ConversionError> {
                match self.integer_parts(rhs, Rule::Trunc) {
                    (Ok(q), Ok(r)) => Ok((q, r)),
                    (Err(e), _) | (_, Err(e)) => Err(e),
                }
            }

            /// Return the integer quotient and nonnegative remainder.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and unrepresentable outputs.
            pub $($qual)? fn checked_div_rem_euclid($($ref)? self, rhs: $($ref)? Self) -> Result<(Self, Self), ConversionError> {
                match self.integer_parts(rhs, Rule::Euclid) {
                    (Ok(q), Ok(r)) => Ok((q, r)),
                    (Err(e), _) | (_, Err(e)) => Err(e),
                }
            }

            /// Truncate the quotient toward zero.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and unrepresentable results.
            pub $($qual)? fn checked_div_int($($ref)? self, rhs: $($ref)? Self) -> Result<Self, ConversionError> {
                self.integer_quotient(rhs, Rule::Trunc)
            }

            /// Round the quotient toward negative infinity.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and unrepresentable results.
            pub $($qual)? fn checked_div_floor($($ref)? self, rhs: $($ref)? Self) -> Result<Self, ConversionError> {
                self.integer_quotient(rhs, Rule::Floor)
            }

            /// Round the quotient toward positive infinity.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and unrepresentable results.
            pub $($qual)? fn checked_div_ceil($($ref)? self, rhs: $($ref)? Self) -> Result<Self, ConversionError> {
                self.integer_quotient(rhs, Rule::Ceil)
            }

            /// Return the Euclidean quotient.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and unrepresentable results.
            pub $($qual)? fn checked_div_euclid($($ref)? self, rhs: $($ref)? Self) -> Result<Self, ConversionError> {
                self.integer_quotient(rhs, Rule::Euclid)
            }

            /// Return the nonnegative Euclidean remainder.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and unrepresentable results.
            pub $($qual)? fn checked_rem_euclid($($ref)? self, rhs: $($ref)? Self) -> Result<Self, ConversionError> {
                self.integer_remainder(rhs, Rule::Euclid)
            }

            /// Return the nearest remainder, breaking quotient ties to even.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and unrepresentable results.
            pub $($qual)? fn checked_rem_near($($ref)? self, rhs: $($ref)? Self) -> Result<Self, ConversionError> {
                self.integer_remainder(rhs, Rule::Near)
            }

            /// Test divisibility without narrowing the quotient.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and exhausted work budgets.
            pub $($qual)? fn checked_is_multiple_of($($ref)? self, rhs: $($ref)? Self) -> Result<bool, ConversionError> {
                match self.integer_remainder(rhs, Rule::Trunc) {
                    Ok(r) => Ok(r.integral_zero()),
                    Err(e) => Err(e),
                }
            }
        }

        impl$(<$(const $s: i16),+>)? DecimalDivRem for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_div_rem(&self, rhs: &Self) -> Result<(Self, Self), ConversionError> {
                self.checked_div_rem($($deref)? rhs)
            }
            fn try_div_rem_euclid(&self, rhs: &Self) -> Result<(Self, Self), ConversionError> {
                self.checked_div_rem_euclid($($deref)? rhs)
            }
            fn try_div_int(&self, rhs: &Self) -> Result<Self, ConversionError> {
                self.checked_div_int($($deref)? rhs)
            }
            fn try_div_floor(&self, rhs: &Self) -> Result<Self, ConversionError> {
                self.checked_div_floor($($deref)? rhs)
            }
            fn try_div_ceil(&self, rhs: &Self) -> Result<Self, ConversionError> {
                self.checked_div_ceil($($deref)? rhs)
            }
            fn try_div_euclid(&self, rhs: &Self) -> Result<Self, ConversionError> {
                self.checked_div_euclid($($deref)? rhs)
            }
            fn try_rem_euclid(&self, rhs: &Self) -> Result<Self, ConversionError> {
                self.checked_rem_euclid($($deref)? rhs)
            }
            fn try_rem_near(&self, rhs: &Self) -> Result<Self, ConversionError> {
                self.checked_rem_near($($deref)? rhs)
            }
            fn try_is_multiple_of(&self, rhs: &Self) -> Result<bool, ConversionError> {
                self.checked_is_multiple_of($($deref)? rhs)
            }
        }
    };
}

/// Unpack once and narrow the two results independently.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s: i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Both signs of a zero coefficient are multiples.
            const fn integral_zero(self) -> bool {
                bounded!(@term $kind, self).exact_zero()
            }

            /// Convert a single exact component, preserving quotient scale zero.
            const fn integer_output(v: Result<Value, ConversionError>, quotient: bool) -> Result<Self, ConversionError> {
                let v = match v { Ok(v) => v, Err(e) => return Err(e) };
                bounded!(@fit $kind, v, quotient)
            }

            /// Divide on limbs. None for each output that does not fit or was
            /// not requested.
            #[cfg_attr(not(debug_assertions), inline(always))]
            const fn integer_limbs<const Q: bool, const R: bool>(
                self,
                b: Self,
                rule: Rule,
            ) -> (Option<Self>, Option<Self>) {
                bounded!(@limbs $kind, self, b, rule)
            }

            /// Return only the quotient.
            const fn integer_quotient(self, b: Self, rule: Rule) -> Result<Self, ConversionError> {
                match self.integer_limbs::<true, false>(b, rule).0 {
                    Some(q) => Ok(q),
                    None => self.integer_wide(b, rule).0,
                }
            }

            /// Return only the remainder.
            const fn integer_remainder(self, b: Self, rule: Rule) -> Result<Self, ConversionError> {
                match self.integer_limbs::<false, true>(b, rule).1 {
                    Some(r) => Ok(r),
                    None => self.integer_wide(b, rule).1,
                }
            }

            /// Return both.
            const fn integer_parts(self, b: Self, rule: Rule) -> Pair<Self> {
                match self.integer_limbs::<true, true>(b, rule) {
                    (Some(q), Some(r)) => (Ok(q), Ok(r)),
                    _ => self.integer_wide(b, rule),
                }
            }

            /// The remainder can fit even when a quotient cannot be stored.
            #[cold]
            const fn integer_wide(self, b: Self, rule: Rule) -> Pair<Self> {
                bounded!(@validate $kind, self, b);
                let (q, r) = split(bounded!(@term $kind, self), bounded!(@term $kind, b), rule);
                (Self::integer_output(q, true), Self::integer_output(r, false))
            }
        }
        api!($t$(<$($s),+>)? $(where $prec)?, const; [] [*]);
    };
    (@term wide, $x:ident) => { $x.fields() };
    (@term runtime_wide, $x:ident) => { $x.fields() };
    (@term numeric, $x:ident) => { $x.fields() };
    (@term $kind:ident, $x:ident) => { $x.fields().wide() };
    (@validate ieee, $x:ident, $y:ident) => {
        if !$x.is_finite() || !$y.is_finite() {
            return (Err(ConversionError::NonFinite), Err(ConversionError::NonFinite));
        }
    };
    (@validate $kind:ident, $x:ident, $y:ident) => {};
    (@limbs ieee, $x:ident, $y:ident, $rule:ident) => {{
        if !$x.is_finite() || !$y.is_finite() {
            return (None, None);
        }
        bounded!(@limbs fixed, $x, $y, $rule)
    }};
    (@limbs numeric, $x:ident, $y:ident, $rule:ident) => {{
        if P <= 18 {
            let (q, r) = $x.fixed64().integer_limbs::<Q, R>($y.fixed64(), $rule);
            return (Self::from_narrow(q), Self::from_narrow(r));
        }
        if P <= 38 {
            let (q, r) = $x.fixed128().integer_limbs::<Q, R>($y.fixed128(), $rule);
            return (Self::from_native(q), Self::from_native(r));
        }
        let (q, r) = $x.into_fixed().integer_limbs::<Q, R>($y.into_fixed(), $rule);
        (Self::from_wide(q), Self::from_wide(r))
    }};
    (@limbs $kind:ident, $x:ident, $y:ident, $rule:ident) => {
        match split_limbs($x.limb_term(), $y.limb_term(), $rule) {
            Some((q, r)) => (
                if Q { Self::from_limb_term(q) } else { None },
                if R { Self::from_limb_term(r) } else { None },
            ),
            None => (None, None),
        }
    };
    (@fit ieee, $v:ident, $q:ident) => {{
        if $q && $v.m.bit_len() != 0 && $v.adjusted() >= Self::DIGITS as i64 {
            Err(ConversionError::Range)
        } else {
            Self::exact_finite($v)
        }
    }};
    (@fit runtime_wide, $v:ident, $q:ident) => { bounded!(@fit runtime, $v, $q) };
    (@fit runtime, $v:ident, $q:ident) => {{
        match Self::fit($v, None) {
            Ok(n) if $q && n.scale() != 0 => Err(ConversionError::Range),
            other => other,
        }
    }};
    (@fit $kind:ident, $v:ident, $q:ident) => {{
        let _ = $q;
        Self::fit($v, None)
    }};
}
bounded!(Bid32, ieee);
bounded!(Bid64, ieee);
bounded!(Bid96, ieee);
bounded!(Bid128, ieee);
bounded!(Bid256, ieee);
bounded!(Dpd32, ieee);
bounded!(Dpd64, ieee);
bounded!(Dpd96, ieee);
bounded!(Dpd128, ieee);
bounded!(Dpd256, ieee);
bounded!(Fixed32<S>, fixed);
bounded!(Fixed64<S>, fixed);
bounded!(Fixed96<S>, fixed);
bounded!(Fixed128<S>, fixed);
bounded!(Fixed256<S>, wide);
bounded!(Numeric<P,S> where P, numeric);
bounded!(Compact64, runtime);
bounded!(Scaled96, runtime);
bounded!(Scaled128, runtime);
bounded!(Scaled256, runtime_wide);
bounded!(DotNetDecimal, runtime);

#[cfg(feature = "alloc")]
api!(Decimal, ; [&] []);

#[cfg(feature = "alloc")]
impl Decimal {
    /// Ignore the sign of zero.
    const fn integral_zero(&self) -> bool {
        self.is_zero()
    }

    /// Return only the quotient.
    fn integer_quotient(&self, b: &Self, rule: Rule) -> Result<Self, ConversionError> {
        self.integer_parts(b, rule).0
    }

    /// Avoid a quotient with as many digits as the exponent gap.
    fn integer_remainder(&self, b: &Self, rule: Rule) -> Result<Self, ConversionError> {
        if self.is_finite()
            && b.is_finite()
            && let Some(x) = self.residue(b)
        {
            return x.integer_parts(b, rule).1;
        }
        self.integer_parts(b, rule).1
    }

    /// Reuse the context's arbitrary-precision quotient and remainder.
    fn integer_parts(&self, b: &Self, rule: Rule) -> Pair<Self> {
        let fail = |e| (Err(e), Err(e));
        if !self.is_finite() || !b.is_finite() {
            return fail(ConversionError::NonFinite);
        }
        if b.is_zero() {
            return fail(ConversionError::DivisionByZero);
        }
        let mut cx = Context::UNLIMITED;
        let check = |x: Self| {
            if x.is_finite() {
                Ok(x)
            } else {
                Err(ConversionError::Range)
            }
        };
        let near = matches!(rule, Rule::Near);
        let (mut q, mut r) = cx.quot_rem(self, b, near, false);
        if cx.status().contains(Status::DIVISION_IMPOSSIBLE) {
            // Context division rejects both outputs when the quotient overflows.
            // Reducing the dividend modulo 2|b| preserves the remainder and
            // quotient parity, including ties in nearest-even division.
            let e = self.exp.min(b.exp);
            // A coarser divisor can only require as many places as the
            // existing dividend has digits. The opposite gap is unbounded.
            let Ok(places) = usize::try_from(b.exp - e) else {
                return fail(ConversionError::Range);
            };
            let m = self
                .coeff
                .shifted_residue(&b.coeff.scale(places), self.exp.abs_diff(e));
            let reduced = Self::raw(self.neg, m, e);
            r = cx.quot_rem(&reduced, b, near, false).1;
        }
        let neg = self.is_sign_negative() ^ b.is_sign_negative();
        if !r.is_zero()
            && match rule {
                Rule::Euclid => self.is_sign_negative(),
                Rule::Floor => neg,
                Rule::Ceil => !neg,
                _ => false,
            }
        {
            q = cx.add(&q, &Decimal::ONE.with_sign(neg));
            if matches!(rule, Rule::Euclid) {
                r = cx.add(&r, &b.abs());
            }
        }
        (check(q), check(r))
    }
}

#[cfg(test)]
mod tests {
    use super::{Limbs, Rule, Tables, Term, Value, Wide, divide, is_zero, split, split_limbs};

    /// Widen a term for the general code.
    fn value<const N: usize>((neg, m, e): Term<N>) -> Value {
        let mut limbs = [0; 8];
        for (to, from) in limbs.iter_mut().zip(m) {
            *to = from;
        }
        Value::new(neg, Wide::from_limbs(limbs), e)
    }

    /// Coefficients of every length, limits, and powers of ten with neighbors.
    fn coefficient<const N: usize>(state: &mut u64, i: usize) -> [u64; N]
    where
        Limbs: Tables<N>,
    {
        let mut next = || {
            *state ^= *state << 13;
            *state ^= *state >> 7;
            *state ^= *state << 17;
            *state
        };
        let mut m = [0; N];
        let bits = next() % (64 * N as u64) + 1;
        for (j, limb) in m.iter_mut().enumerate() {
            let keep = bits.saturating_sub(64 * j as u64).min(64) as u32;
            *limb = next() & u64::MAX.checked_shr(64 - keep).unwrap_or(0);
        }
        let k = next() as usize % Limbs::DIVISORS.len();
        match i % 6 {
            0 => [u64::MAX; N],
            1 => Limbs::DIVISORS.get(k).unwrap().power,
            2 => {
                let mut z = Limbs::DIVISORS.get(k).unwrap().power;
                z[0] ^= 1;
                z
            }
            3 => {
                let mut z = [0; N];
                z[0] = next() % 12;
                z
            }
            _ => m,
        }
    }

    fn check<const N: usize>()
    where
        Limbs: Tables<N>,
    {
        let mut state = 11 * N as u64;
        let rules = [
            Rule::Trunc,
            Rule::Euclid,
            Rule::Floor,
            Rule::Ceil,
            Rule::Near,
        ];
        let last = Limbs::DIVISORS.len() as i64;
        let mut covered = 0;
        for i in 0..60_000usize {
            let (a, b) = (
                coefficient::<N>(&mut state, i),
                coefficient::<N>(&mut state, i / 6),
            );
            let gap = match i % 4 {
                0 => 0,
                1 => state as i64 % 4,
                _ => state as i64 % (last + 2),
            };
            let a = (state >> 60 & 1 == 0, a, gap);
            let mut b = (state >> 61 & 1 == 0, b, 0);
            if i % 5 == 0 && !is_zero(&a.1) {
                // Ties of the nearest quotient need an even divisor.
                b = (b.0, a.1, gap);
                b.1[0] &= !1;
            }
            for rule in rules {
                let Some((q, r)) = split_limbs(a, b, rule) else {
                    continue;
                };
                covered += 1;
                let (want_q, want_r) = split(value(a), value(b), rule);
                for (z, want) in [(q, want_q), (r, want_r)] {
                    let (z, want) = (value(z), want.unwrap());
                    assert_eq!((z.neg, z.m, z.e), (want.neg, want.m, want.e), "{a:?} {b:?}");
                }
            }
        }
        assert!(covered > 60_000, "{covered}");
    }

    #[test]
    fn limbs_match_general_division() {
        check::<1>();
        check::<2>();
        check::<4>();
    }

    #[test]
    fn wide_quotient_boundaries() {
        for width in [
            128, 129, 192, 255, 256, 257, 258, 319, 320, 321, 384, 448, 499, 500, 501, 511, 512,
        ] {
            let top = Wide::ONE.wrapping_shl(width - 1);
            for d in [
                top,
                top.wrapping_add(Wide::ONE),
                top.wrapping_mul(Wide::from(2u64)).wrapping_sub(Wide::ONE),
            ] {
                for gap in [
                    0, 1, 2, 10, 11, 12, 13, 63, 64, 127, 128, 191, 192, 254, 255,
                ] {
                    if width + gap > 512 {
                        continue;
                    }
                    let exact = d.wrapping_shl(gap);
                    for n in [
                        exact.wrapping_sub(Wide::ONE),
                        exact,
                        exact.wrapping_add(Wide::ONE),
                        Wide::MAX,
                    ] {
                        let (q, r) = divide(n, d);
                        assert_eq!((q, r), n.div_rem(d));
                        assert!(r < d);
                        assert_eq!(q.checked_mul(d).and_then(|v| v.checked_add(r)), Some(n));
                    }
                }
            }
        }
    }

    #[test]
    fn wide_division_matches_ruint() {
        let mut state = 5;
        for i in 0..60_000usize {
            let [a, b, c, d] = coefficient::<4>(&mut state, i);
            let [e, f, g, h] = coefficient::<4>(&mut state, i / 6);
            let n = match i % 3 {
                0 => Wide::from_limbs([a, b, c, d, 0, 0, 0, 0]),
                _ => Wide::from_limbs([a, b, c, d, e, f, g, h]),
            };
            let [a, b, c, d] = coefficient::<4>(&mut state, i / 36);
            let high = if i % 8 == 0 { [e, f, 0, 0] } else { [0; 4] };
            let [e, f, g, h] = high;
            let d = Wide::from_limbs([a, b, c, d, e, f, g, h]);
            if d.is_zero() {
                continue;
            }
            assert_eq!(divide(n, d), (n / d, n % d), "{n} / {d}");
        }
    }

    /// Half of an odd multiple is a tie, which needs the parity.
    #[test]
    fn nearest_ties() {
        for (n, q) in [(1, 0), (3, 2), (5, 2), (7, 4)] {
            for neg in [false, true] {
                let (z, r) =
                    split_limbs::<2>((neg, [n * 7, 0], 0), (false, [14, 0], 0), Rule::Near)
                        .unwrap();
                assert_eq!(z.1, [q, 0]);
                assert_eq!((r.0, r.1), (neg ^ (n < 2 * q), [7, 0]));
            }
        }
    }
}
