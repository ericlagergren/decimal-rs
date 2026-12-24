//! Operators for [`DotNetDecimal`], so that application code can use it
//! like a primitive number. They panic where the checked methods fail.

use core::{
    fmt::Write,
    iter::{Product, Sum},
    ops,
};

use super::DotNetDecimal;
use crate::{ConversionError, Rounding, literal::Buffer};

impl DotNetDecimal {
    /// Two at scale zero.
    pub const TWO: Self = Self([2, 0, 0, 0]);
    /// Ten at scale zero.
    pub const TEN: Self = Self([10, 0, 0, 0]);
    /// One hundred at scale zero.
    pub const ONE_HUNDRED: Self = Self([100, 0, 0, 0]);

    /// Place a machine word at scale zero.
    pub(crate) const fn integer(neg: bool, n: u64) -> Self {
        Self([n as u32, (n >> 32) as u32, 0, (neg as u32) << 31])
    }

    /// Clear the sign, preserving the scale.
    pub const fn abs(self) -> Self {
        let [low, mid, high, flags] = self.0;
        Self([low, mid, high, flags & !(1 << 31)])
    }

    /// Round an `f64` to a number of significant digits, without trailing
    /// zeros. Fifteen digits recover any short decimal that was stored in
    /// the `f64`, and hide the binary noise of a few operations.
    ///
    /// ```
    /// use decimal::{DotNetDecimal, dec};
    /// assert_eq!(DotNetDecimal::from_f64_digits(0.05 * 0.1, 15)?, dec!(0.005 as DotNetDecimal));
    /// # Ok::<(), decimal::ConversionError>(())
    /// ```
    ///
    /// # Errors
    ///
    /// Rejects nonfinite values, overflow and a count outside `1..=28`.
    pub fn from_f64_digits(x: f64, digits: usize) -> Result<Self, ConversionError> {
        if !x.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if !(1..=28).contains(&digits) {
            return Err(ConversionError::Invalid);
        }
        let mut text = Buffer::default();
        let places = digits - 1;
        write!(text, "{x:.places$e}").map_err(|_| ConversionError::Invalid)?;
        let text = text.text().map_err(|_| ConversionError::Invalid)?;
        crate::DecimalDecompose::try_reduce(&Self::parse_round(text, Rounding::HalfEven)?)
    }
}

/// Report overflow and zero divisors at the operator, as integers do.
#[expect(clippy::panic, reason = "operators have no error channel")]
#[track_caller]
#[cold]
const fn fail(e: ConversionError) -> ! {
    match e {
        ConversionError::DivisionByZero => panic!("attempt to divide a decimal by zero"),
        _ => panic!("decimal arithmetic overflowed"),
    }
}

/// All ownership forms of one operator.
macro_rules! operator {
    ($trait:ident, $name:ident, $assign:ident, $method:ident, $checked:ident) => {
        impl ops::$trait for DotNetDecimal {
            type Output = Self;

            #[track_caller]
            fn $name(self, rhs: Self) -> Self {
                match self.$checked(rhs) {
                    Ok(x) => x,
                    Err(e) => fail(e),
                }
            }
        }

        impl ops::$trait<&Self> for DotNetDecimal {
            type Output = Self;

            #[track_caller]
            fn $name(self, rhs: &Self) -> Self {
                ops::$trait::$name(self, *rhs)
            }
        }

        impl ops::$trait<DotNetDecimal> for &DotNetDecimal {
            type Output = DotNetDecimal;

            #[track_caller]
            fn $name(self, rhs: DotNetDecimal) -> DotNetDecimal {
                ops::$trait::$name(*self, rhs)
            }
        }

        impl ops::$trait for &DotNetDecimal {
            type Output = DotNetDecimal;

            #[track_caller]
            fn $name(self, rhs: Self) -> DotNetDecimal {
                ops::$trait::$name(*self, *rhs)
            }
        }

        impl ops::$assign for DotNetDecimal {
            #[track_caller]
            fn $method(&mut self, rhs: Self) {
                *self = ops::$trait::$name(*self, rhs)
            }
        }

        impl ops::$assign<&Self> for DotNetDecimal {
            #[track_caller]
            fn $method(&mut self, rhs: &Self) {
                *self = ops::$trait::$name(*self, *rhs)
            }
        }
    };
}
operator!(Add, add, AddAssign, add_assign, checked_add);
operator!(Sub, sub, SubAssign, sub_assign, checked_sub);
operator!(Mul, mul, MulAssign, mul_assign, checked_mul);
operator!(Div, div, DivAssign, div_assign, checked_div);
operator!(Rem, rem, RemAssign, rem_assign, checked_rem);

impl Sum for DotNetDecimal {
    fn sum<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.reduce(ops::Add::add).unwrap_or(Self::ZERO)
    }
}

impl<'a> Sum<&'a Self> for DotNetDecimal {
    fn sum<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
        iter.copied().sum()
    }
}

impl Product for DotNetDecimal {
    fn product<I: Iterator<Item = Self>>(iter: I) -> Self {
        iter.reduce(ops::Mul::mul).unwrap_or(Self::ONE)
    }
}

impl<'a> Product<&'a Self> for DotNetDecimal {
    fn product<I: Iterator<Item = &'a Self>>(iter: I) -> Self {
        iter.copied().product()
    }
}
