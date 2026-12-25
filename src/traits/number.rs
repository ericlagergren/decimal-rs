//! Arithmetic across decimal representations.

#[cfg(feature = "alloc")]
use alloc::borrow::Cow;

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DecimalClassify, DecimalRound,
    DotNetDecimal, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128,
    Fixed256, Kind, Numeric, Rounding, Scaled96, Scaled128, Scaled256,
    bounded::Value,
    elementary::{self, Output},
    interchange::Decoded,
};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal};

/// The number module is private. Only representations with a complete
/// conversion path in every supported feature set implement this trait.
pub trait SealedOperand {}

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
///
/// This trait is sealed. Downstream code can use it as a generic bound.
/// Convert a custom type into a supported representation before passing
/// it to decimal operations. An external implementation would have to
/// support both the core-only and allocating conversion paths.
///
/// ```compile_fail,E0277
/// # extern crate alloc;
/// struct External;
/// impl decimal::DecimalOperand for External {
///     # #[cfg(feature = "alloc")]
///     # fn as_decimal(&self) -> alloc::borrow::Cow<'_, decimal::Decimal> {
///     #     alloc::borrow::Cow::Owned(decimal::Decimal::ZERO)
///     # }
/// }
/// ```
pub trait DecimalOperand: SealedOperand {
    /// Full IEEE fields, including a diagnostic wider than u128.
    #[doc(hidden)]
    fn wide_word(&self) -> Option<crate::interchange::Fields> {
        None
    }

    /// Full-width finite coefficient when the compact representation is too small.
    #[doc(hidden)]
    fn extended(&self) -> Option<([u64; 4], i32)> {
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
impl SealedOperand for Decimal {}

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

/// Convenience bound for the full common API. Prefer a narrower trait
/// when an algorithm needs only one group of operations. On concrete
/// types, import the trait that defines the method.
///
/// IEEE results use the format precision and nearest-even rounding.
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
pub trait DecimalMath:
    DecimalConvert
    + DecimalArithmetic
    + crate::DecimalFused
    + crate::DecimalDivRem
    + crate::DecimalInspect
    + crate::DecimalDecompose
    + crate::DecimalFraction
    + crate::DecimalPolynomialRoot
    + crate::DecimalPolynomial
    + crate::DecimalSpacing
    + crate::DecimalQuadrature
    + crate::DecimalInterpolate
    + crate::DecimalMean
    + crate::DecimalWeightedMean
    + DecimalSpecial
    + crate::DecimalMoments
    + crate::DecimalNorm
    + DecimalRoots
    + DecimalExp
    + DecimalTrig
    + DecimalHyperbolic
    + DecimalRound
{
}
impl<T> DecimalMath for T where
    T: DecimalConvert
        + DecimalArithmetic
        + crate::DecimalFused
        + crate::DecimalDivRem
        + crate::DecimalInspect
        + crate::DecimalDecompose
        + crate::DecimalFraction
        + crate::DecimalPolynomialRoot
        + crate::DecimalPolynomial
        + crate::DecimalSpacing
        + crate::DecimalQuadrature
        + crate::DecimalInterpolate
        + crate::DecimalMean
        + crate::DecimalWeightedMean
        + DecimalSpecial
        + crate::DecimalMoments
        + crate::DecimalNorm
        + DecimalRoots
        + DecimalExp
        + DecimalTrig
        + DecimalHyperbolic
        + DecimalRound
{
}

/// Exact and rounded conversion from any supported representation.
pub trait DecimalConvert: DecimalOperand + Sized {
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
    /// use decimal::{ConversionError, DecimalConvert, Fixed64, d32};
    ///
    /// let x = "1.25".parse::<d32>()?;
    /// assert_eq!(Fixed64::<2>::try_from_exact(&x)?.raw(), 125);
    /// assert_eq!(Fixed64::<1>::try_from_exact(&x), Err(ConversionError::Inexact));
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError>;

    /// Round once to the destination precision and scale. IEEE destinations
    /// preserve signaling NaNs and keep the low digits of oversized payloads.
    /// An unbounded destination preserves the input exactly.
    ///
    /// # Errors
    ///
    /// Fixed-point types reject nonfinite inputs and overflow. An operand
    /// must provide a representation available in the current build.
    ///
    /// ```
    /// use decimal::{DecimalConvert, Dpd64, Fixed64, Rounding};
    ///
    /// let price = "1.245".parse::<Dpd64>()?;
    /// let cents = Fixed64::<2>::try_from_rounded(&price, Rounding::HalfEven)?;
    /// assert_eq!(cents.raw(), 124);
    /// # Ok::<(), Box<dyn std::error::Error>>(())
    /// ```
    fn try_from_rounded(x: &impl DecimalOperand, mode: Rounding) -> Result<Self, ConversionError>;
}

/// Checked, same-representation arithmetic. Floating formats can return
/// infinities and NaNs. Fixed-point products and quotients use ties to even.
pub trait DecimalArithmetic: DecimalClassify + Clone {
    /// Return the magnitude without rounding or quieting signaling NaNs.
    ///
    /// # Errors
    ///
    /// Signed fixed-point types reject the minimum coefficient.
    fn try_abs(&self) -> Result<Self, ConversionError> {
        if self.is_sign_negative() {
            self.try_neg()
        } else {
            Ok(self.clone())
        }
    }

    /// Return this magnitude with the sign of the other operand.
    ///
    /// # Errors
    ///
    /// A signed fixed-point minimum has no positive counterpart.
    fn try_copy_sign(&self, other: &Self) -> Result<Self, ConversionError> {
        if self.is_sign_negative() == other.is_sign_negative() {
            Ok(self.clone())
        } else {
            self.try_neg()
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
}

/// Roots and Euclidean norms.
pub trait DecimalRoots: Sized {
    /// Three-dimensional Euclidean norm, with one final rounding.
    ///
    /// # Errors
    ///
    /// A fixed-point result can exceed the coefficient range.
    fn try_hypot3(&self, y: &Self, z: &Self) -> Result<Self, ConversionError>;

    functions! {
        /// Square root.
        try_sqrt;
        /// Cube root, including negative arguments.
        try_cbrt;
        /// Euclidean norm.
        try_hypot(other);
    }
}

/// Exponentials, logarithms and powers.
pub trait DecimalExp: Sized {
    /// Euler's number rounded to the destination format.
    ///
    /// # Errors
    ///
    /// A fixed-point scale may leave too few integer digits to hold e.
    fn try_e() -> Result<Self, ConversionError>;

    /// Integer power without first rounding the exponent to this format.
    ///
    /// # Errors
    ///
    /// Fixed-point types reject overflow and nonfinite results.
    fn try_powi(&self, exponent: i32) -> Result<Self, ConversionError>;

    functions! {
        /// Natural exponential.
        try_exp;
        /// Base-two exponential.
        try_exp2;
        /// Natural exponential minus one, retaining small differences.
        try_exp_m1;
        /// Natural logarithm.
        try_ln;
        /// Natural logarithm of one plus the operand.
        try_ln_1p;
        /// Base-two logarithm.
        try_log2;
        /// Logarithm in a positive base other than one.
        try_log(base);
        /// Base-ten logarithm.
        try_log10;
        /// Power with a decimal exponent.
        try_pow(exponent);
    }
}

/// Trigonometric functions in radians.
pub trait DecimalTrig: Sized {
    /// The circle constant rounded to the destination format.
    ///
    /// # Errors
    ///
    /// A fixed-point scale may leave too few integer digits to hold pi.
    fn try_pi() -> Result<Self, ConversionError>;

    /// Sine and cosine of the same angle.
    ///
    /// # Errors
    ///
    /// Returns the first error if either result cannot fit.
    fn try_sin_cos(&self) -> Result<(Self, Self), ConversionError> {
        Ok((self.try_sin()?, self.try_cos()?))
    }

    functions! {
        /// Sine in radians.
        try_sin;
        /// Cosine in radians.
        try_cos;
        /// Sine of pi times the operand, reducing before multiplication.
        try_sin_pi;
        /// Cosine of pi times the operand, reducing before multiplication.
        try_cos_pi;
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

/// Special functions computed with guard digits. Correct rounding is not guaranteed.
pub trait DecimalSpecial: Sized {
    functions! {
        /// Gaussian error function.
        try_erf;
        /// Complementary error function, including small positive tails.
        try_erfc;
        /// Real gamma. Negative integer poles are invalid.
        try_gamma;
    }
}

/// Hyperbolic functions and their real inverses.
pub trait DecimalHyperbolic: Sized {
    functions! {
        /// Hyperbolic sine.
        try_sinh;
        /// Hyperbolic cosine.
        try_cosh;
        /// Hyperbolic tangent.
        try_tanh;
        /// Inverse hyperbolic sine.
        try_asinh;
        /// Inverse hyperbolic cosine.
        try_acosh;
        /// Inverse hyperbolic tangent.
        try_atanh;
    }
}

/// Decode a wide signed coefficient for allocation-free cross-format conversions.
pub(crate) fn extended(x: &impl DecimalOperand) -> Option<Value> {
    let (words, scale) = x.extended()?;
    let mut v = Fixed256::<0>::from_raw(words).fields();
    v.e = -i64::from(scale);
    Some(v)
}

/// Only i32 scales and decimal256 can exceed the ordinary reduction
/// table. Their alloc builds keep the full adaptive runtime reducer.
macro_rules! radians {
    (Scaled96, $emit:ident $($args:tt)*) => {radians!(@large $emit $($args)*);};
    (Scaled128, $emit:ident $($args:tt)*) => {radians!(@large $emit $($args)*);};
    (Scaled256, $emit:ident $($args:tt)*) => {radians!(@large $emit $($args)*);};
    (Bid256, $emit:ident $($args:tt)*) => {radians!(@large $emit $($args)*);};
    (Dpd256, $emit:ident $($args:tt)*) => {radians!(@large $emit $($args)*);};
    (@large $emit:ident $($args:tt)*) => {
        #[cfg(feature="alloc")]
        $emit!([] extended_trig,extended_sin_cos $($args)*);
        #[cfg(not(feature="alloc"))]
        $emit!([const] trig,sin_cos $($args)*);
    };
    ($t:ident, $emit:ident $($args:tt)*) => {
        $emit!([const] trig,sin_cos $($args)*);
    };
}
pub(crate) use radians;
const _: () = assert!(32768 + 210 <= elementary::constants::TURNS.len());

/// Resolve the backend and operand count at compile time. In particular,
/// unary calls never construct or decode a placeholder second operand.
macro_rules! math {
    (@trig bounded, $t:ident, sin, $x:ident) => { $x.try_sin() };
    (@trig bounded, $t:ident, cos, $x:ident) => { $x.try_cos() };
    (@trig bounded, $t:ident, tan, $x:ident) => { $x.try_tan() };
    (@trig bounded, $t:ident, sin_cos, $x:ident) => { $x.try_sin_cos() };
    (@trig $backend:ident, $t:ident, $op:ident, $x:ident) => {
        math!($backend, $op, $x)
    };
    (context, powi, $x:ident, $n:ident) => {
        Ok(Context::default().powi($x, $n))
    };
    (bounded, powi, $x:ident, $n:ident) => {{
        let x = elementary::Input::from($x.fields());
        let n = Decoded::finite($n < 0, u128::from($n.unsigned_abs()), 0).into();
        if let Some(z) = elementary::small_power(&x, &n, Self::POWER_DIGITS) {
            return Self::finish_math(elementary::Output::Finite(z), Rounding::HalfEven);
        }
        if let Some(z) = Self::quick(elementary::plan::pow(&x, &n), Rounding::HalfEven) {
            return Ok(z);
        }
        if Self::power_exceeds(&x, &n) {
            return Err(ConversionError::Range);
        }
        Self::finish_math(elementary::pow(x, n), Rounding::HalfEven)
    }};
    (bounded, pi) => { Self::try_pi() };
    (bounded, e) => { Self::try_e() };
    (bounded, cbrt, $x:ident) => { $x.try_cbrt() };
    (bounded, hypot, $x:ident, $y:ident) => { $x.try_hypot($y) };
    (bounded, hypot3, $x:ident, $y:ident, $z:ident) => { $x.try_hypot3($y,$z) };
    (ieee_root, $x:ident) => { Ok($x.sqrt()) };
    (context_root, $x:ident) => { math!(context, sqrt, $x) };
    (fixed_root, $x:ident) => { crate::DecimalFixed::try_sqrt_round($x, Rounding::HalfEven) };
    (context, $op:ident $(, $arg:ident)*) => {{
        let mut ctx = Context::DEFAULT;
        Ok(ctx.$op($($arg),*))
    }};
    (ieee, sin_cos, $x:ident) => {{
        let ((s, sf), (c, cf)) = $x.sin_cos_round(Rounding::HalfEven);
        if (sf | cf).contains(crate::Status::INSUFFICIENT_STORAGE) {
            Err(ConversionError::Range)
        } else {
            Ok((s, c))
        }
    }};
    (ieee, exp, $x:ident) => { math!(@rounded $x, exp_round) };
    (ieee, exp2, $x:ident) => { math!(@rounded $x, exp2_round) };
    (ieee, exp_m1, $x:ident) => { math!(@rounded $x, exp_m1_round) };
    (ieee, ln, $x:ident) => { math!(@rounded $x, ln_round) };
    (ieee, ln_1p, $x:ident) => { math!(@rounded $x, ln_1p_round) };
    (ieee, log2, $x:ident) => { math!(@rounded $x, log2_round) };
    (ieee, log10, $x:ident) => { math!(@rounded $x, log10_round) };
    (ieee, sin, $x:ident) => { math!(@rounded $x, sin_round) };
    (ieee, cos, $x:ident) => { math!(@rounded $x, cos_round) };
    (ieee, tan, $x:ident) => { math!(@rounded $x, tan_round) };
    (ieee, sin_pi, $x:ident) => { math!(@rounded $x, sin_pi_round) };
    (ieee, cos_pi, $x:ident) => { math!(@rounded $x, cos_pi_round) };
    (ieee, asin, $x:ident) => { math!(@rounded $x, asin_round) };
    (ieee, acos, $x:ident) => { math!(@rounded $x, acos_round) };
    (ieee, atan, $x:ident) => { math!(@rounded $x, atan_round) };
    (ieee, sinh, $x:ident) => { math!(@rounded $x, sinh_round) };
    (ieee, cosh, $x:ident) => { math!(@rounded $x, cosh_round) };
    (ieee, tanh, $x:ident) => { math!(@rounded $x, tanh_round) };
    (ieee, asinh, $x:ident) => { math!(@rounded $x, asinh_round) };
    (ieee, acosh, $x:ident) => { math!(@rounded $x, acosh_round) };
    (ieee, atanh, $x:ident) => { math!(@rounded $x, atanh_round) };
    (ieee, atan2, $y:ident, $x:ident) => { math!(@rounded $y, atan2_round, $x) };
    (@rounded $x:ident, $op:ident $(, $other:ident)?) => {{
        let (value, flags) = $x.$op($(*$other,)? Rounding::HalfEven);
        if flags.contains(crate::Status::INSUFFICIENT_STORAGE) {
            Err(ConversionError::Range)
        } else {
            Ok(value)
        }
    }};
    (ieee, $op:ident $(, $arg:ident)*) => {
        math!(bounded, $op $(, $arg)*)
    };
    // These have no fast kernel.
    (bounded, erf, $x:ident) => { math!(@wide erf, $x) };
    (bounded, erfc, $x:ident) => { math!(@wide erfc, $x) };
    (bounded, gamma, $x:ident) => { math!(@wide gamma, $x) };
    (@wide $op:ident, $x:ident) => {
        Self::finish_math(elementary::$op($x.fields().into()), Rounding::HalfEven)
    };
    (bounded, $op:ident, $x:ident) => {{
        let x = elementary::Input::from($x.fields());
        math!(@planned $op, x)
    }};
    (bounded, $op:ident, $x:ident, $y:ident) => {{
        let x = elementary::Input::from($x.fields());
        let y = elementary::Input::from($y.fields());
        math!(@planned $op, x, y)
    }};
    // Fall back to the wide workspace when the fast result is uncertain.
    (@planned $op:ident $(, $arg:ident)+) => {{
        if let Some(z) = Self::quick(elementary::plan::$op($(&$arg),+), Rounding::HalfEven) {
            return Ok(z);
        }
        Self::finish_math(elementary::$op($($arg),+), Rounding::HalfEven)
    }};
    (@impl $backend:ident, $root:ident, $t:ident $(<$($scale:ident),+>)? $(where $prec:ident)?) => {
        impl$(<$(const $scale: i16),+>)? DecimalRoots for $t$(<$($scale),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_sqrt(&self) -> Result<Self, ConversionError> {
                math!($root, self)
            }

            fn try_hypot3(&self, y: &Self, z: &Self) -> Result<Self, ConversionError> {
                math!($backend, hypot3, self, y, z)
            }

            math!(@methods $backend;
                try_cbrt => cbrt;
                try_hypot => hypot(other);
            );
        }

        impl$(<$(const $scale: i16),+>)? DecimalExp for $t$(<$($scale),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_e() -> Result<Self, ConversionError> {
                math!($backend, e)
            }

            fn try_powi(&self, exponent: i32) -> Result<Self, ConversionError> {
                math!($backend, powi, self, exponent)
            }

            math!(@methods $backend;
                try_exp => exp;
                try_exp2 => exp2;
                try_exp_m1 => exp_m1;
                try_ln => ln;
                try_ln_1p => ln_1p;
                try_log2 => log2;
                try_log => log_base(base);
                try_log10 => log10;
                try_pow => pow(exponent);
            );
        }

        impl$(<$(const $scale: i16),+>)? DecimalTrig for $t$(<$($scale),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_pi() -> Result<Self, ConversionError> {
                math!($backend, pi)
            }

            fn try_sin(&self) -> Result<Self, ConversionError> {
                math!(@trig $backend, $t, sin, self)
            }

            fn try_cos(&self) -> Result<Self, ConversionError> {
                math!(@trig $backend, $t, cos, self)
            }

            fn try_tan(&self) -> Result<Self, ConversionError> {
                math!(@trig $backend, $t, tan, self)
            }

            fn try_sin_cos(&self) -> Result<(Self, Self), ConversionError> {
                math!(@trig $backend, $t, sin_cos, self)
            }

            math!(@methods $backend;
                try_sin_pi => sin_pi;
                try_cos_pi => cos_pi;
                try_asin => asin;
                try_acos => acos;
                try_atan => atan;
                try_atan2 => atan2(x);
            );
        }

        impl$(<$(const $scale: i16),+>)? DecimalSpecial for $t$(<$($scale),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            math!(@methods $backend;
                try_erf => erf;
                try_erfc => erfc;
                try_gamma => gamma;
            );
        }

        impl$(<$(const $scale: i16),+>)? DecimalHyperbolic for $t$(<$($scale),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            math!(@methods $backend;
                try_sinh => sinh;
                try_cosh => cosh;
                try_tanh => tanh;
                try_asinh => asinh;
                try_acosh => acosh;
                try_atanh => atanh;
            );
        }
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
    ($t:ident) => {
        math!(@impl ieee, ieee_root, $t);

        impl DecimalConvert for $t {
            fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
                if let Some(v) = x.bounded() {
                    return Self::exact(v);
                }
                if let Some(v)=x.wide_word(){return Self::exact_wide(v)}
                if let Some(v) = extended(x) {
                    return Self::exact_finite(v);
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

            fn try_from_rounded(x: &impl DecimalOperand, mode: Rounding) -> Result<Self, ConversionError> {
                Self::try_from_with_status(x, mode).map(|(z, _)| z)
            }
        }

        impl DecimalArithmetic for $t {
            fn try_mul_add(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
                Ok(self.mul_add(*b, *c))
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
    ($t:ident $(,$wide:ident)?) => {
        impl SealedOperand for $t {}

        impl DecimalOperand for $t {
            fn bounded(&self) -> Option<Decoded> {
                interchange!(@inline self $(,$wide)?)
            }
            fn wide_word(&self)->Option<crate::interchange::Fields>{
                interchange!(@wide self $(,$wide)?)
            }

            #[cfg(feature = "alloc")]
            fn as_decimal(&self) -> Cow<'_, Decimal> {
                Cow::Owned(self.to_decimal())
            }
        }

        impl $t {
            /// Round a fast approximation if the result is certain.
            #[inline(never)]
            pub(crate) const fn quick(op: Option<elementary::approx::Op>, mode: Rounding) -> Option<Self> {
                Self::quick_round(crate::elementary::kernel::some!(op), mode)
            }

            /// Longest exact power that rounds quickly.
            pub(crate) const POWER_DIGITS: u64 = if $t::DIGITS <= 16 {
                77
            } else {
                $t::DIGITS as u64 + 77
            };

            /// Overflow is a result, not an error.
            pub(crate) const fn power_exceeds(_: &elementary::Input, _: &elementary::Input) -> bool {
                false
            }

            /// Round a bounded result or preserve the diagnostic payload.
            pub(crate) const fn finish_math(z: Output, mode:Rounding) -> Result<Self, ConversionError> {
                match z {
                    Output::Range => Err(ConversionError::Range),
                    Output::Finite(v) if matches!(mode,Rounding::HalfEven) => Ok(Self::rounded(v)),
                    Output::Finite(v) => Ok(Self::reduction_round(v,mode).0),
                    Output::Special(s) => Self::exact_wide(s),
                }
            }
        }

        floating!($t);
    };
    (@inline $x:ident)=>{Some($x.fields())};
    (@inline $x:ident,wide)=>{None};
    (@wide $x:ident)=>{None};
    (@wide $x:ident,wide)=>{Some($x.fields())};
}

#[cfg(feature = "alloc")]
math!(@impl context, context_root, Decimal);

#[cfg(feature = "alloc")]
impl DecimalConvert for Decimal {
    fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
        Ok(x.as_decimal().into_owned())
    }

    fn try_from_rounded(x: &impl DecimalOperand, _: Rounding) -> Result<Self, ConversionError> {
        Self::try_from_exact(x)
    }
}

#[cfg(feature = "alloc")]
impl DecimalArithmetic for Decimal {
    fn try_mul_add(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
        let mut ctx = Context::UNLIMITED;
        Ok(ctx.fma(self, b, c))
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

interchange!(Bid32);
interchange!(Bid64);
interchange!(Bid96);
interchange!(Bid128);
interchange!(Bid256, wide);
interchange!(Dpd256, wide);
interchange!(Dpd32);
interchange!(Dpd64);
interchange!(Dpd96);
interchange!(Dpd128);

impl<const S: i16> SealedOperand for Fixed256<S> {}
impl SealedOperand for Scaled256 {}
impl DecimalOperand for Scaled256 {
    fn extended(&self) -> Option<([u64; 4], i32)> {
        Some((self.raw(), self.scale()))
    }
    #[cfg(feature = "alloc")]
    fn as_decimal(&self) -> Cow<'_, Decimal> {
        Cow::Owned((*self).into())
    }
}

impl<const P: i16, const S: i16> SealedOperand for Numeric<P, S> where (): crate::NumericPrecision<P>
{}
impl<const P: i16, const S: i16> DecimalOperand for Numeric<P, S>
where
    (): crate::NumericPrecision<P>,
{
    fn extended(&self) -> Option<([u64; 4], i32)> {
        Some((self.raw(), i32::from(S)))
    }

    #[cfg(feature = "alloc")]
    fn as_decimal(&self) -> Cow<'_, Decimal> {
        Cow::Owned((*self).into())
    }
}

impl<const S: i16> DecimalOperand for Fixed256<S> {
    fn extended(&self) -> Option<([u64; 4], i32)> {
        Some((self.raw(), i32::from(S)))
    }

    #[cfg(feature = "alloc")]
    fn as_decimal(&self) -> Cow<'_, Decimal> {
        Cow::Owned((*self).into())
    }
}

/// Keep checked arithmetic on the native coefficient paths. In particular,
/// a fixed product must be rounded directly to the requested scale.
macro_rules! fixed {
    ($t:ident $(<$($scale:ident),+>)? $(where $prec:ident)?, $neg:expr $(, $round:expr)?) => {
        fixed!(@operand $t$(<$($scale),+>)?);
        fixed!(@impl $t$(<$($scale),+>)? $(where $prec)?, $neg $(, $round)?);
    };
    (@constant) => { false };
    (@constant <$($scale:ident),+>) => { true };
    (@operand Fixed256<S>) => {};
    (@operand Numeric<P,S>) => {};
    (@operand Scaled256) => {};
    (@operand $t:ident $(<$($scale:ident),+>)?) => {
        impl$(<$(const $scale: i16),+>)? SealedOperand for $t$(<$($scale),+>)? {}

        impl$(<$(const $scale: i16),+>)? DecimalOperand for $t$(<$($scale),+>)? {
            fn bounded(&self) -> Option<Decoded> {
                Some(self.fields())
            }

            #[cfg(feature = "alloc")]
            fn as_decimal(&self) -> Cow<'_, Decimal> {
                Cow::Owned((*self).into())
            }
        }

    };
    (@impl $t:ident $(<$($scale:ident),+>)? $(where $prec:ident)?, $neg:expr $(, $round:expr)?) => {
        impl$(<$(const $scale: i16),+>)? $t$(<$($scale),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Fit both ends of a fast approximation. A runtime scale also
            /// depends on whether the result is exact. Truncation separates
            /// the ends of an interval around a representable value.
            #[inline(never)]
            pub(crate) const fn quick(op: Option<elementary::approx::Op>, mode: Rounding) -> Option<Self> {
                let op = crate::elementary::kernel::some!(op);
                let (lo, hi) = crate::elementary::kernel::some!(match size_of::<Self>() {
                    ..=8 => crate::elementary::kernel::some!(op.eval::<2>()).interval(),
                    9..=20 => crate::elementary::kernel::some!(op.eval::<3>()).interval(),
                    _ => crate::elementary::kernel::some!(op.eval::<5>()).interval(),
                });
                Self::within(lo, hi, mode)
            }

            /// Like [`Self::quick`] for the sine and cosine after one
            /// reduction.
            #[inline(never)]
            pub(crate) const fn quick_pair(x: Option<elementary::approx::Arg>, mode: Rounding) -> Option<(Self, Self)> {
                let x = crate::elementary::kernel::some!(x);
                let ((a, b), (c, d)) = crate::elementary::kernel::some!(match size_of::<Self>() {
                    ..=8 => elementary::approx::angle_intervals::<2>(x),
                    9..=20 => elementary::approx::angle_intervals::<3>(x),
                    _ => elementary::approx::angle_intervals::<5>(x),
                });
                Some((
                    crate::elementary::kernel::some!(Self::within(a, b, mode)),
                    crate::elementary::kernel::some!(Self::within(c, d, mode)),
                ))
            }

            /// Round an interval if every value in it has the same result.
            const fn within(
                lo: crate::bounded::Value,
                hi: crate::bounded::Value,
                mode: Rounding,
            ) -> Option<Self> {
                if !fixed!(@constant $(<$($scale),+>)?) {
                    crate::elementary::kernel::some!(Self::same(lo, hi, Rounding::Down));
                }
                Self::same(lo, hi, mode)
            }

            /// Longest exact power that rounds quickly.
            pub(crate) const POWER_DIGITS: u64 = match size_of::<Self>() {
                ..=12 => 77,
                13..=24 => 116,
                _ => 153,
            };

            /// Whether an integer power is certainly out of range.
            pub(crate) const fn power_exceeds(x: &elementary::Input, y: &elementary::Input) -> bool {
                let top = const { Self::MAX.fields().elementary().top() };
                elementary::power_exceeds(x, y, top)
            }

            /// Common rounded value of both ends of an interval.
            const fn same(
                lo: crate::bounded::Value,
                hi: crate::bounded::Value,
                mode: Rounding,
            ) -> Option<Self> {
                let (Ok(a), Ok(b)) = (Self::fit(lo, Some(mode)), Self::fit(hi, Some(mode))) else {
                    return None;
                };
                if a.fields().elementary().same(&b.fields().elementary()) {
                    return Some(a);
                }
                None
            }

            /// Apply the destination scale once and reject special values.
            pub(crate) const fn finish_math(z: Output, mode:Rounding) -> Result<Self, ConversionError> {
                match z {
                    Output::Range => Err(ConversionError::Range),
                    Output::Finite(v) => Self::fit(v, Some(mode)),
                    Output::Special(_) => Err(ConversionError::NonFinite),
                }
            }
        }

        math!(@impl bounded, fixed_root, $t$(<$($scale),+>)? $(where $prec)?);

        impl$(<$(const $scale: i16),+>)? DecimalConvert for $t$(<$($scale),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_from_exact(x: &impl DecimalOperand) -> Result<Self, ConversionError> {
                Self::from_operand(x, None)
            }

            fn try_from_rounded(x: &impl DecimalOperand, mode: Rounding) -> Result<Self, ConversionError> {
                Self::from_operand(x, Some(mode))
            }
        }

        impl$(<$(const $scale: i16),+>)? $t$(<$($scale),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Keep the original coefficient until the destination has chosen
            /// a scale. In particular, a Fixed256 input may need all four limbs.
            fn from_operand(x: &impl DecimalOperand, mode: Option<Rounding>) -> Result<Self, ConversionError> {
                if let Some(v) = x.bounded() {
                    if v.kind != Kind::Finite {
                        return Err(ConversionError::NonFinite);
                    }
                    return Self::fit(v.wide(), mode);
                }
                if let Some(v)=x.wide_word(){
                    if v.kind!=Kind::Finite{return Err(ConversionError::NonFinite)}
                    return Self::fit(v.wide(),mode)
                }
                if let Some(v) = extended(x) {
                    return Self::fit(v, mode);
                }
                #[cfg(feature = "alloc")]
                {
                    let value = x.as_decimal();
                    match mode {
                        Some(r) => Self::round_from(value.as_ref(), r),
                        None => Self::try_from(value.as_ref()),
                    }
                }
                #[cfg(not(feature = "alloc"))]
                {
                    Err(ConversionError::Range)
                }
            }
        }

        impl$(<$(const $scale: i16),+>)? DecimalArithmetic for $t$(<$($scale),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_mul_add(&self, b: &Self, c: &Self) -> Result<Self, ConversionError> {
                crate::DecimalFixed::try_mul_add_round(self, b, c, Rounding::HalfEven)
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
fixed!(Numeric<P,S> where P, Self::checked_neg, Rounding::HalfEven);
fixed!(Fixed128<S>, Self::checked_neg, Rounding::HalfEven);
fixed!(Scaled96, Self::checked_neg, Rounding::HalfEven);
fixed!(Scaled128, Self::checked_neg, Rounding::HalfEven);
fixed!(Compact64, Self::checked_neg, Rounding::HalfEven);
fixed!(Scaled256, Self::checked_neg, Rounding::HalfEven);
fixed!(DotNetDecimal, |v: Self| Ok(-v));
