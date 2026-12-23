//! Arithmetic across decimal representations.

#[cfg(feature = "alloc")]
use alloc::borrow::Cow;

#[cfg(feature = "alloc")]
use crate::{Context, Decimal};
use crate::{
    ConversionError, Decimal32, Decimal64, Decimal128, DotNetDecimal, Fixed64, Fixed96, Fixed128,
    Kind, Rounding,
    bid::Decoded,
    bounded::Value,
    elementary::{self, Function, Output},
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

/// Conversion policy for a result computed by a shared math kernel.
pub trait Target: DecimalOperand + Sized {
    /// Evaluate an elementary function with this representation's backend.
    fn evaluate(op: Function, x: Option<&Self>, y: Option<&Self>) -> Result<Self, ConversionError>;
    /// Form a product and sum with a single final rounding.
    fn fused(&self, b: &Self, c: &Self) -> Result<Self, ConversionError>;
}

/// Declares the unary and binary functions and their common implementations.
macro_rules! functions {
    (@rhs) => { None };
    (@rhs $rhs:ident) => { Some($rhs) };
    ($($(#[$doc:meta])* $method:ident => $op:ident $(($rhs:ident))?;)*) => {
        $(
            $(#[$doc])*
            ///
            /// # Errors
            ///
            /// A fixed-point destination rejects nonfinite results and
            /// magnitudes that cannot fit after rounding.
            fn $method(&self, $($rhs: &Self,)?) -> Result<Self, ConversionError> {
                Self::evaluate(Function::$op, Some(self), functions!(@rhs $($rhs)?))
            }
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
    fn try_mul_add(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
        self.fused(b, c)
    }

    /// The circle constant rounded to the destination format.
    ///
    /// # Errors
    ///
    /// A fixed-point scale may leave too few integer digits to hold pi.
    fn try_pi() -> Result<Self, ConversionError> {
        Self::evaluate(Function::Pi, None, None)
    }

    /// Euler's number rounded to the destination format.
    ///
    /// # Errors
    ///
    /// A fixed-point scale may leave too few integer digits to hold e.
    fn try_e() -> Result<Self, ConversionError> {
        Self::evaluate(Function::E, None, None)
    }

    functions! {
        /// Square root.
        try_sqrt => Sqrt;
        /// Natural exponential.
        try_exp => Exp;
        /// Natural logarithm.
        try_ln => Ln;
        /// Base-ten logarithm.
        try_log10 => Log10;
        /// Power with a decimal exponent.
        try_pow => Pow(exponent);
        /// Euclidean norm.
        try_hypot => Hypot(other);
        /// Sine in radians.
        try_sin => Sin;
        /// Cosine in radians.
        try_cos => Cos;
        /// Tangent in radians.
        try_tan => Tan;
        /// Inverse sine in radians.
        try_asin => Asin;
        /// Inverse cosine in radians.
        try_acos => Acos;
        /// Inverse tangent in radians.
        try_atan => Atan;
        /// Polar angle of (x, self) in radians.
        try_atan2 => Atan2(x);
    }
}

#[cfg(feature = "alloc")]
impl Target for Decimal {
    fn evaluate(op: Function, x: Option<&Self>, y: Option<&Self>) -> Result<Self, ConversionError> {
        let mut c = Context::DEFAULT;
        let zero = Decimal::ZERO;
        let (x, y) = (x.unwrap_or(&zero), y.unwrap_or(&zero));
        Ok(match op {
            Function::Pi => c.pi(),
            Function::E => c.e(),
            Function::Sqrt => c.sqrt(x),
            Function::Exp => c.exp(x),
            Function::Ln => c.ln(x),
            Function::Log10 => c.log10(x),
            Function::Pow => c.pow(x, y),
            Function::Hypot => c.hypot(x, y),
            Function::Sin => c.sin(x),
            Function::Cos => c.cos(x),
            Function::Tan => c.tan(x),
            Function::Asin => c.asin(x),
            Function::Acos => c.acos(x),
            Function::Atan => c.atan(x),
            Function::Atan2 => c.atan2(x, y),
        })
    }
    fn fused(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
        let mut ctx = Context::DEFAULT;
        Ok(ctx.fma(self, b, c))
    }
}

/// Floating operators already select the correct format and rounding.
macro_rules! floating {
    ($t:ty) => {
        impl DecimalMath for $t {
            fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
                if let Some(v) = x.bounded() {
                    return Self::exact(v);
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

        impl Target for $t {
            fn evaluate(
                op: Function,
                x: Option<&Self>,
                y: Option<&Self>,
            ) -> Result<Self, ConversionError> {
                let x = x.copied().unwrap_or_default();
                if op == Function::Sqrt {
                    return Ok(x.sqrt());
                }
                let y = y.copied().unwrap_or_default();
                match elementary::evaluate(op, x.fields(), y.fields()) {
                    Output::Finite(v) => Ok(Self::rounded(v)),
                    Output::Special(s) => Self::exact(s),
                }
            }
            fn fused(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
                Ok(self.mul_add(*b, *c))
            }
        }

        floating!($t);
    };
}

#[cfg(feature = "alloc")]
impl DecimalMath for Decimal {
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

/// Keep checked arithmetic on the native coefficient paths. In particular,
/// a fixed product must be rounded directly to the requested scale.
macro_rules! fixed {
    ($t:ident $(<$scale:ident>)?, $neg:expr $(, $round:expr)?) => {
        impl$(<const $scale: u8>)? DecimalOperand for $t$(<$scale>)? {
            fn bounded(&self) -> Option<Decoded> {
                Some(self.fields())
            }

            #[cfg(feature = "alloc")]
            fn as_decimal(&self) -> Cow<'_, Decimal> {
                Cow::Owned((*self).into())
            }
        }

        impl$(<const $scale: u8>)? Target for $t$(<$scale>)? {
            fn evaluate(
                op: Function,
                x: Option<&Self>,
                y: Option<&Self>,
            ) -> Result<Self, ConversionError> {
                let x = x.copied().unwrap_or_default().fields();
                let y = y.copied().unwrap_or_default().fields();
                match elementary::evaluate(op, x, y) {
                    Output::Finite(v) => Self::fit(v, Some(Rounding::HalfEven)),
                    Output::Special(_) => Err(ConversionError::NonFinite),
                }
            }

            fn fused(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
                let product = Value::product(self.fields(), b.fields());
                let sum = product.sum(c.fields().wide(), false);
                Self::fit(sum, Some(Rounding::HalfEven))
            }
        }

        impl$(<const $scale: u8>)? DecimalMath for $t$(<$scale>)? {
            fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
                if let Some(v) = x.bounded() {
                    if v.kind != Kind::Finite {
                        return Err(ConversionError::NonFinite);
                    }
                    return Self::fit(v.wide(), None);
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

fixed!(Fixed64<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(Fixed96<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(Fixed128<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(DotNetDecimal, |v: Self| Ok(-v));
