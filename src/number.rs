//! Arithmetic across decimal representations.

use alloc::borrow::Cow;

use crate::{
    Context, ConversionError, Decimal, Decimal32, Decimal64, Decimal128, DotNetDecimal, Fixed64,
    Fixed96, Fixed128, Rounding,
};

/// A decimal operand that can be expanded exactly, without rounding.
///
/// Borrowing a [`Decimal`] leaves even a heap-backed coefficient in
/// place. The compact types expand into a stack value. Use this trait
/// for mixed inputs when the caller chooses the result precision.
///
/// ```
/// use decimal::{Context, Decimal, DecimalOperand, Fixed64, d32};
///
/// fn norm(x: &impl DecimalOperand, y: &impl DecimalOperand) -> Decimal {
///     let mut ctx = Context::DECIMAL128;
///     ctx.hypot(x, y)
/// }
///
/// let a = Fixed64::<2>::from_raw(300);
/// let b = "4".parse::<d32>()?;
/// assert_eq!(norm(&a, &b), Decimal::from(5));
/// # Ok::<(), decimal::ParseError>(())
/// ```
pub trait DecimalOperand {
    /// Borrows or expands an operand, preserving its sign and exponent.
    fn as_decimal(&self) -> Cow<'_, Decimal>;
}

impl DecimalOperand for Decimal {
    fn as_decimal(&self) -> Cow<'_, Decimal> {
        Cow::Borrowed(self)
    }
}

/// Conversion policy for a result computed by a shared math kernel.
pub trait Target: DecimalOperand + Sized {
    /// Precision and exponent bounds used for transcendental evaluation.
    const WORK: Context;

    /// Context for the fused operation. Fixed-point inputs use exact intermediates.
    const FUSED: Context = Self::WORK;

    /// Narrows the final result according to this format's rounding policy.
    fn finish(x: Decimal) -> Result<Self, ConversionError>;
}

/// Declares the unary and binary functions and their common implementations.
macro_rules! functions {
    ($($(#[$doc:meta])* $method:ident => $op:ident $(($rhs:ident))?;)*) => {
        $(
            $(#[$doc])*
            ///
            /// # Errors
            ///
            /// A fixed-point destination rejects nonfinite results and
            /// magnitudes that cannot fit after rounding.
            fn $method(&self, $($rhs: &Self,)?) -> Result<Self, ConversionError> {
                let mut ctx = Self::WORK;
                let result = ctx.$op(self, $($rhs,)?);
                Self::finish(result)
            }
        )*
    };
}

/// Shared, same-type decimal arithmetic.
///
/// Floating-point results use the format's native precision and
/// nearest-even rounding. [`Decimal`] uses [`Context::DEFAULT`].
/// Infinities and NaNs are valid floating-point results. Call the
/// methods on [`Context`] directly when conditions or a different
/// precision matter.
///
/// Fixed-point arithmetic checks overflow and division by zero.
/// Multiplication and division use nearest-even rounding. The math
/// functions evaluate with extra digits before rounding to the target
/// scale. Guard digits do not guarantee correct rounding near a tie.
///
/// ```
/// use decimal::{ConversionError, DecimalMath, Fixed64, d64};
///
/// fn diagonal<T: DecimalMath>(a: &T, b: &T) -> Result<T, ConversionError> {
///     a.try_hypot(b)
/// }
///
/// type Cents = Fixed64<2>;
/// let x = Cents::from_raw(300);
/// let y = Cents::from_raw(400);
/// assert_eq!(diagonal(&x, &y)?.raw(), 500);
/// assert_eq!(diagonal(&d64::ONE, &d64::ZERO)?, d64::ONE);
/// # Ok::<(), ConversionError>(())
/// ```
pub trait DecimalMath: DecimalOperand + Clone + PartialOrd + Sized + Target {
    /// Convert an operand without changing its numerical value.
    ///
    /// The destination may use a different scale. Signed fixed-point
    /// coefficients have just one zero. IEEE conversions canonicalize
    /// redundant encodings.
    ///
    /// # Errors
    ///
    /// Rejects overflow, inexact conversion, unsupported special values
    /// and NaN payloads too wide for the destination.
    ///
    /// ```
    /// use decimal::{ConversionError, DecimalMath, Fixed64, d32};
    ///
    /// let x = "1.25".parse::<d32>()?;
    /// assert_eq!(Fixed64::<2>::try_from_exact(&x)?.raw(), 125);
    /// assert_eq!(Fixed64::<1>::try_from_exact(&x), Err(ConversionError::Inexact));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError>;

    /// Return the magnitude without rounding or quieting signaling NaNs.
    ///
    /// # Errors
    ///
    /// Signed fixed-point types reject the minimum coefficient.
    fn try_abs(&self) -> Result<Self, ConversionError> {
        if self.as_decimal().is_sign_negative() {
            self.try_neg()
        } else {
            Ok(self.clone())
        }
    }

    /// Reverses the sign.
    ///
    /// # Errors
    ///
    /// Signed fixed-point types reject the minimum coefficient.
    fn try_neg(&self) -> Result<Self, ConversionError>;

    /// Adds two values.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] on fixed-point overflow.
    fn try_add(&self, rhs: &Self) -> Result<Self, ConversionError>;

    /// Subtracts the second value.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] on fixed-point overflow.
    fn try_sub(&self, rhs: &Self) -> Result<Self, ConversionError>;

    /// Multiplies two values.
    ///
    /// # Errors
    ///
    /// Returns [`ConversionError::Range`] on fixed-point overflow.
    fn try_mul(&self, rhs: &Self) -> Result<Self, ConversionError>;

    /// Divides two values.
    ///
    /// # Errors
    ///
    /// Fixed-point types reject zero divisors and overflow.
    fn try_div(&self, rhs: &Self) -> Result<Self, ConversionError>;

    /// Remainder after truncating division.
    ///
    /// # Errors
    ///
    /// Fixed-point types reject zero divisors.
    fn try_rem(&self, rhs: &Self) -> Result<Self, ConversionError>;

    /// Fused multiply-add. The product has no intermediate rounding.
    ///
    /// # Errors
    ///
    /// A fixed-point result outside the coefficient range returns
    /// [`ConversionError::Range`].
    fn try_mul_add(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
        let mut ctx = Self::FUSED;
        Self::finish(ctx.fma(self, b, c))
    }

    /// The circle constant rounded to the destination format.
    ///
    /// # Errors
    ///
    /// A fixed-point scale may leave too few integer digits to hold pi.
    fn try_pi() -> Result<Self, ConversionError> {
        let mut ctx = Self::WORK;
        Self::finish(ctx.pi())
    }

    /// Euler's number rounded to the destination format.
    ///
    /// # Errors
    ///
    /// A fixed-point scale may leave too few integer digits to hold e.
    fn try_e() -> Result<Self, ConversionError> {
        let mut ctx = Self::WORK;
        Self::finish(ctx.e())
    }

    functions! {
        /// Square root.
        try_sqrt => sqrt;
        /// Natural exponential.
        try_exp => exp;
        /// Natural logarithm.
        try_ln => ln;
        /// Base-ten logarithm.
        try_log10 => log10;
        /// Power with a decimal exponent.
        try_pow => pow(exponent);
        /// Euclidean norm.
        try_hypot => hypot(other);
        /// Sine in radians.
        try_sin => sin;
        /// Cosine in radians.
        try_cos => cos;
        /// Tangent in radians.
        try_tan => tan;
        /// Inverse sine in radians.
        try_asin => asin;
        /// Inverse cosine in radians.
        try_acos => acos;
        /// Inverse tangent in radians.
        try_atan => atan;
        /// Polar angle of (x, self) in radians.
        try_atan2 => atan2(x);
    }
}

impl Target for Decimal {
    const WORK: Context = Context::DEFAULT;

    fn finish(x: Decimal) -> Result<Self, ConversionError> {
        Ok(x)
    }
}

/// Floating operators already select the correct format and rounding.
macro_rules! floating {
    ($t:ty, $convert:expr) => {
        impl DecimalMath for $t {
            fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
                ($convert)(x.as_decimal())
            }

            fn try_neg(&self) -> Result<Self, ConversionError> {
                Ok(-self)
            }

            fn try_add(&self, rhs: &Self) -> Result<Self, ConversionError> {
                Ok(self + rhs)
            }

            fn try_sub(&self, rhs: &Self) -> Result<Self, ConversionError> {
                Ok(self - rhs)
            }

            fn try_mul(&self, rhs: &Self) -> Result<Self, ConversionError> {
                Ok(self * rhs)
            }

            fn try_div(&self, rhs: &Self) -> Result<Self, ConversionError> {
                Ok(self / rhs)
            }

            fn try_rem(&self, rhs: &Self) -> Result<Self, ConversionError> {
                Ok(self % rhs)
            }
        }
    };
}

/// Expands compact inputs without first rounding to the default context.
macro_rules! interchange {
    ($t:ty, $ctx:ident) => {
        impl DecimalOperand for $t {
            fn as_decimal(&self) -> Cow<'_, Decimal> {
                Cow::Owned(self.to_decimal())
            }
        }

        impl Target for $t {
            const WORK: Context = Context::$ctx;

            fn finish(x: Decimal) -> Result<Self, ConversionError> {
                Self::try_from(&x)
            }
        }

        floating!($t, |x: Cow<'_, Decimal>| Self::try_from(x.as_ref()));
    };
}

floating!(Decimal, |x: Cow<'_, Decimal>| Ok(x.into_owned()));
interchange!(Decimal32, DECIMAL32);
interchange!(Decimal64, DECIMAL64);
interchange!(Decimal128, DECIMAL128);

/// Keep checked arithmetic on the native coefficient paths. In particular,
/// a fixed product must be rounded directly to the requested scale.
macro_rules! fixed {
    ($t:ident $(<$scale:ident>)?, $neg:expr $(, $round:expr)?) => {
        impl$(<const $scale: u8>)? DecimalOperand for $t$(<$scale>)? {
            fn as_decimal(&self) -> Cow<'_, Decimal> {
                Cow::Owned((*self).into())
            }
        }

        impl$(<const $scale: u8>)? Target for $t$(<$scale>)? {
            // A signed 128-bit coefficient has at most 39 digits. Two
            // squares and their sum need at most 78 digits. Keep a few
            // more places for the root and transcendental functions.
            const WORK: Context = Context { p: 84, ..Context::DEFAULT };
            const FUSED: Context = Context::UNLIMITED;

            fn finish(x: Decimal) -> Result<Self, ConversionError> {
                Self::round_from(&x, Rounding::HalfEven)
            }
        }

        impl$(<const $scale: u8>)? DecimalMath for $t$(<$scale>)? {
            fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
                Self::try_from(x.as_decimal().as_ref())
            }

            fn try_neg(&self) -> Result<Self, ConversionError> {
                ($neg)(*self)
            }

            fn try_add(&self, rhs: &Self) -> Result<Self, ConversionError> {
                self.checked_add(*rhs)
            }

            fn try_sub(&self, rhs: &Self) -> Result<Self, ConversionError> {
                self.checked_sub(*rhs)
            }

            fn try_mul(&self, rhs: &Self) -> Result<Self, ConversionError> {
                self.checked_mul(*rhs $(, $round)?)
            }

            fn try_div(&self, rhs: &Self) -> Result<Self, ConversionError> {
                self.checked_div(*rhs $(, $round)?)
            }

            fn try_rem(&self, rhs: &Self) -> Result<Self, ConversionError> {
                self.checked_rem(*rhs)
            }
        }
    };
}

fixed!(Fixed64<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(Fixed96<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(Fixed128<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(DotNetDecimal, |v: Self| Ok(-v));
