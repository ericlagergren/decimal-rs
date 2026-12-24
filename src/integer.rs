//! Exact division of finite decimal values with an integral quotient.

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
    bounded::{POWERS, Value, Wide, greater, product_256},
};
#[cfg(feature = "alloc")]
use crate::{BigUint, Context, Decimal, Status};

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

/// Subtract the divisor starting at the most significant quotient bit.
/// Before each step the residual is less than twice the shifted divisor.
pub(crate) const fn divide(mut n: Wide, d: Wide) -> (Wide, Wide) {
    if greater(d, n) {
        return (Wide::ZERO, n);
    }
    if n.bit_len() <= 128 {
        let (a, b) = (short(n), short(d));
        return (extend(a / b), extend(a % b));
    }
    let mut q = Wide::ZERO;
    let mut i = n.bit_len() - d.bit_len() + 1;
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
                self.integer_parts(rhs, Rule::Trunc).0
            }

            /// Round the quotient toward negative infinity.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and unrepresentable results.
            pub $($qual)? fn checked_div_floor($($ref)? self, rhs: $($ref)? Self) -> Result<Self, ConversionError> {
                self.integer_parts(rhs, Rule::Floor).0
            }

            /// Round the quotient toward positive infinity.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and unrepresentable results.
            pub $($qual)? fn checked_div_ceil($($ref)? self, rhs: $($ref)? Self) -> Result<Self, ConversionError> {
                self.integer_parts(rhs, Rule::Ceil).0
            }

            /// Return the Euclidean quotient.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs, zero divisors and unrepresentable results.
            pub $($qual)? fn checked_div_euclid($($ref)? self, rhs: $($ref)? Self) -> Result<Self, ConversionError> {
                self.integer_parts(rhs, Rule::Euclid).0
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

            /// The quotient is free once both operands are unpacked.
            const fn integer_remainder(self, b: Self, rule: Rule) -> Result<Self, ConversionError> {
                self.integer_parts(b, rule).1
            }

            /// The remainder can fit even when a quotient cannot be stored.
            const fn integer_parts(self, b: Self, rule: Rule) -> Pair<Self> {
                bounded!(@validate $kind, self, b);
                let (q, r) = split(bounded!(@term $kind, self), bounded!(@term $kind, b), rule);
                (Self::integer_output(q, true), Self::integer_output(r, false))
            }
        }
        api!($t$(<$($s),+>)? $(where $prec)?, const; [] [*]);
    };
    (@term wide, $x:ident) => { $x.fields() };
    (@term runtime_wide, $x:ident) => { $x.fields() };
    (@term $kind:ident, $x:ident) => { $x.fields().wide() };
    (@validate ieee, $x:ident, $y:ident) => {
        if !$x.is_finite() || !$y.is_finite() {
            return (Err(ConversionError::NonFinite), Err(ConversionError::NonFinite));
        }
    };
    (@validate $kind:ident, $x:ident, $y:ident) => {};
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
bounded!(Numeric<P,S> where P, wide);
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
            let modulus = b.coeff.scale(places).big() << 1usize;
            let shift = BigUint::from(self.exp.abs_diff(e));
            let factor = BigUint::from(10u8).modpow(&shift, &modulus);
            let m = (self.coefficient() % &modulus) * factor % modulus;
            let reduced = Self::raw(self.neg, m.into(), e);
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
