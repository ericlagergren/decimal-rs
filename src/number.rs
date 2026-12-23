//! Arithmetic across decimal representations.

#[cfg(feature = "alloc")]
use alloc::borrow::Cow;

#[cfg(feature = "alloc")]
use crate::{Context, Decimal};
use crate::{
    ConversionError, Decimal32, Decimal64, Decimal128, DotNetDecimal, Dpd32, Dpd64, Dpd128,
    Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Kind, Rounding, Scaled96, Scaled128,
    bounded::Value,
    elementary::{self, Output},
    interchange::Decoded,
};

/// A decimal operand that can be expanded exactly, without rounding.
///
/// Borrowing a `Decimal` leaves even a heap-backed coefficient in
/// place. The compact types expand into a stack value. Use this trait
/// for mixed inputs when the caller chooses the result precision.
///
/// ```
/// # #[cfg(feature = "alloc")] {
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
/// # }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub trait DecimalOperand {
    /// Full-width finite coefficient when the compact representation is too small.
    #[doc(hidden)]
    fn extended(&self) -> Option<([u64; 4], i16)> {
        None
    }

    /// Provide the bounded representation when the coefficient is inline.
    #[doc(hidden)]
    fn bounded(&self) -> Option<Decoded> {
        None
    }

    #[cfg(feature = "alloc")]
    /// Borrows or expands an operand, preserving its sign and exponent.
    fn as_decimal(&self) -> Cow<'_, Decimal>;
}

#[cfg(feature = "alloc")]
impl DecimalOperand for Decimal {
    fn bounded(&self) -> Option<Decoded> {
        Decoded::from_rounded(self)
    }

    fn as_decimal(&self) -> Cow<'_, Decimal> {
        Cow::Borrowed(self)
    }
}

/// Declare the fallible math methods on the public trait.
macro_rules! functions {
    ($($(#[$doc:meta])* $method:ident $(($rhs:ident))?;)*) => {
        $(
            $(#[$doc])*
            ///
            /// # Errors
            ///
            /// A fixed-point destination rejects nonfinite results and
            /// magnitudes that cannot fit after rounding.
            fn $method(&self, $($rhs: &Self,)?) -> Result<Self, ConversionError>;
        )*
    };
}

/// Shared, same-type decimal arithmetic.
///
/// Floating-point results use the format's native precision and
/// nearest-even rounding. `Decimal` uses `Context::DEFAULT`.
/// Infinities and NaNs are valid floating-point results. Call the
/// methods on `Context` directly when conditions or a different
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
pub trait DecimalMath: DecimalOperand + Clone + PartialOrd + Sized {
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
        let neg = match self.bounded() {
            Some(v) => v.neg,
            #[cfg(feature = "alloc")]
            None => self.as_decimal().is_sign_negative(),
            #[cfg(not(feature = "alloc"))]
            None => return Err(ConversionError::Range),
        };
        if neg {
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
    fn try_mul_add(&self, b: &Self, c: &Self) -> Result<Self, ConversionError>;

    /// The circle constant rounded to the destination format.
    ///
    /// # Errors
    ///
    /// A fixed-point scale may leave too few integer digits to hold pi.
    fn try_pi() -> Result<Self, ConversionError>;

    /// Euler's number rounded to the destination format.
    ///
    /// # Errors
    ///
    /// A fixed-point scale may leave too few integer digits to hold e.
    fn try_e() -> Result<Self, ConversionError>;

    functions! {
        /// Square root.
        try_sqrt;
        /// Natural exponential.
        try_exp;
        /// Natural logarithm.
        try_ln;
        /// Base-ten logarithm.
        try_log10;
        /// Power with a decimal exponent.
        try_pow(exponent);
        /// Euclidean norm.
        try_hypot(other);
        /// Sine in radians.
        try_sin;
        /// Cosine in radians.
        try_cos;
        /// Tangent in radians.
        try_tan;
        /// Inverse sine in radians.
        try_asin;
        /// Inverse cosine in radians.
        try_acos;
        /// Inverse tangent in radians.
        try_atan;
        /// Polar angle of (x, self) in radians.
        try_atan2(x);
    }
}

/// Decode a wide signed coefficient for allocation-free cross-format conversions.
fn extended(x: &impl DecimalOperand) -> Option<Value> {
    let (words, scale) = x.extended()?;
    let mut v = Fixed256::<0>::from_raw(words).fields();
    v.e = -i64::from(scale);
    Some(v)
}

/// Resolve the backend and operand count at compile time. In particular,
/// unary calls never construct or decode a placeholder second operand.
macro_rules! math {
    (context, $op:ident $(, $arg:ident)*) => {{
        let mut ctx = Context::DEFAULT;
        Ok(ctx.$op($($arg),*))
    }};
    (bounded, $op:ident $(, $arg:ident)*) => {
        Self::finish_math(elementary::$op($(elementary::Input::from($arg.fields())),*))
    };
    ($backend:ident) => {
        fn try_pi() -> Result<Self, ConversionError> {
            math!($backend, pi)
        }

        fn try_e() -> Result<Self, ConversionError> {
            math!($backend, e)
        }

        math!(@methods $backend;
            try_exp => exp;
            try_ln => ln;
            try_log10 => log10;
            try_pow => pow(exponent);
            try_hypot => hypot(other);
            try_sin => sin;
            try_cos => cos;
            try_tan => tan;
            try_asin => asin;
            try_acos => acos;
            try_atan => atan;
            try_atan2 => atan2(x);
        );
    };
    (@methods $backend:ident; $($method:ident => $op:ident $(($rhs:ident))?;)*) => {
        $(
            fn $method(&self, $($rhs: &Self,)?) -> Result<Self, ConversionError> {
                math!($backend, $op, self $(, $rhs)?)
            }
        )*
    };
}

/// Floating operators already select the correct format and rounding.
macro_rules! floating {
    ($t:ty) => {
        impl DecimalMath for $t {
            math!(bounded);

            fn try_sqrt(&self) -> Result<Self, ConversionError> {
                Ok(self.sqrt())
            }

            fn try_mul_add(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
                Ok(self.mul_add(*b, *c))
            }

            fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
                if let Some(v) = x.bounded() {
                    return Self::exact(v);
                }
                if let Some(mut v) = extended(x) {
                    v.strip(77);
                    let m = u128::try_from(v.m).map_err(|_| ConversionError::Inexact)?;
                    return Self::exact(Decoded::finite(v.neg, m, v.e));
                }
                #[cfg(feature = "alloc")]
                {
                    Self::try_from(x.as_decimal().as_ref())
                }
                #[cfg(not(feature = "alloc"))]
                {
                    Err(ConversionError::Range)
                }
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

/// Interchange operands share the generic API with fixed point, but
/// regular arithmetic, fused products and roots use their own word format.
macro_rules! interchange {
    ($t:ty) => {
        impl DecimalOperand for $t {
            fn bounded(&self) -> Option<Decoded> {
                Some(self.fields())
            }

            #[cfg(feature = "alloc")]
            fn as_decimal(&self) -> Cow<'_, Decimal> {
                Cow::Owned(self.to_decimal())
            }
        }

        impl $t {
            /// Round a bounded result or preserve the diagnostic payload.
            fn finish_math(z: Output) -> Result<Self, ConversionError> {
                match z {
                    Output::Range => Err(ConversionError::Range),
                    Output::Finite(v) => Ok(Self::rounded(v)),
                    Output::Special(s) => Self::exact(s),
                }
            }
        }

        floating!($t);
    };
}

#[cfg(feature = "alloc")]
impl DecimalMath for Decimal {
    math!(context);

    fn try_sqrt(&self) -> Result<Self, ConversionError> {
        math!(context, sqrt, self)
    }

    fn try_mul_add(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
        math!(context, fma, self, b, c)
    }

    fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
        Ok(x.as_decimal().into_owned())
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

interchange!(Decimal32);
interchange!(Decimal64);
interchange!(Decimal128);
interchange!(Dpd32);
interchange!(Dpd64);
interchange!(Dpd128);

impl<const S: i16> DecimalOperand for Fixed256<S> {
    fn extended(&self) -> Option<([u64; 4], i16)> {
        Some((self.raw(), S))
    }

    #[cfg(feature = "alloc")]
    fn as_decimal(&self) -> Cow<'_, Decimal> {
        Cow::Owned((*self).into())
    }
}

/// Keep checked arithmetic on the native coefficient paths. In particular,
/// a fixed product must be rounded directly to the requested scale.
macro_rules! fixed {
    (@fma Fixed256) => {
        fn try_abs(&self) -> Result<Self, ConversionError> {
            if self.is_sign_negative() { self.checked_neg() } else { Ok(*self) }
        }

        fn try_mul_add(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
            self.checked_mul_add(*b, *c, Rounding::HalfEven)
        }
    };
    (@fma $t:ident) => {
        fn try_mul_add(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
            let product = Value::product(self.fields(), b.fields());
            let sum = product.sum(c.fields().wide(), false);
            Self::fit(sum, Some(Rounding::HalfEven))
        }
    };
    ($t:ident $(<$scale:ident>)?, $neg:expr $(, $round:expr)?) => {
        fixed!(@operand $t$(<$scale>)?);
        fixed!(@impl $t$(<$scale>)?, $neg $(, $round)?);
    };
    (@operand Fixed256<S>) => {};
    (@operand $t:ident $(<$scale:ident>)?) => {
        impl$(<const $scale: i16>)? DecimalOperand for $t$(<$scale>)? {
            fn bounded(&self) -> Option<Decoded> {
                Some(self.fields())
            }

            #[cfg(feature = "alloc")]
            fn as_decimal(&self) -> Cow<'_, Decimal> {
                Cow::Owned((*self).into())
            }
        }

    };
    (@impl $t:ident $(<$scale:ident>)?, $neg:expr $(, $round:expr)?) => {
        impl$(<const $scale: i16>)? $t$(<$scale>)? {
            /// Apply the destination scale once and reject special values.
            fn finish_math(z: Output) -> Result<Self, ConversionError> {
                match z {
                    Output::Range => Err(ConversionError::Range),
                    Output::Finite(v) => Self::fit(v, Some(Rounding::HalfEven)),
                    Output::Special(_) => Err(ConversionError::NonFinite),
                }
            }
        }

        impl$(<const $scale: i16>)? DecimalMath for $t$(<$scale>)? {
            math!(bounded);

            fn try_sqrt(&self) -> Result<Self, ConversionError> {
                math!(bounded, sqrt, self)
            }

            fixed!(@fma $t);

            fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
                if let Some(v) = x.bounded() {
                    if v.kind != Kind::Finite {
                        return Err(ConversionError::NonFinite);
                    }
                    return Self::fit(v.wide(), None);
                }
                if let Some(v) = extended(x) {
                    return Self::fit(v, None);
                }
                #[cfg(feature = "alloc")]
                {
                    Self::try_from(x.as_decimal().as_ref())
                }
                #[cfg(not(feature = "alloc"))]
                {
                    Err(ConversionError::Range)
                }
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

fixed!(Fixed32<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(Fixed64<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(Fixed96<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(Fixed256<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(Fixed128<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(Scaled96, Self::checked_neg, Rounding::HalfEven);
fixed!(Scaled128, Self::checked_neg, Rounding::HalfEven);
fixed!(DotNetDecimal, |v: Self| Ok(-v));
