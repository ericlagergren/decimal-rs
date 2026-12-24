//! Operations on pairs of products. No intermediate product is rounded.

use core::cmp::Ordering;

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Rounding,
    Scaled96, Scaled128, Scaled256,
    bounded::{Value, greater, product_256},
    interchange::Decoded,
};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal};

/// Two products with a single rounding or an exact comparison.
///
/// Floating formats propagate special values. For arbitrary precision
/// the default precision is unlimited subject to resource limits.
/// Use a context for a specific precision or to inspect flags.
///
/// ```
/// use decimal::{DecimalFused, Fixed64};
/// type Cents = Fixed64<2>;
/// let x = Cents::from_raw(5);
/// let y = Cents::from_raw(10);
/// assert_eq!(x.try_mul_add_mul(&y, &x, &y)?.raw(), 1);
/// # Ok::<(), decimal::ConversionError>(())
/// ```
pub trait DecimalFused: Sized {
    /// Compare `self * b` with `c * d` exactly, even outside the result range.
    /// Returns None for NaNs and zero times infinity.
    fn cmp_products(&self, b: &Self, c: &Self, d: &Self) -> Option<Ordering>;

    /// Compute `self * b + c * d` with ties to even.
    ///
    /// # Errors
    ///
    /// Rejects a fixed-point overflow after rounding.
    fn try_mul_add_mul(&self, b: &Self, c: &Self, d: &Self) -> Result<Self, ConversionError> {
        self.try_mul_add_mul_round(b, c, d, Rounding::HalfEven)
    }

    /// Compute `self * b - c * d` with ties to even.
    ///
    /// # Errors
    ///
    /// Rejects a fixed-point overflow after rounding.
    fn try_mul_sub_mul(&self, b: &Self, c: &Self, d: &Self) -> Result<Self, ConversionError> {
        self.try_mul_sub_mul_round(b, c, d, Rounding::HalfEven)
    }

    /// Compute `self * b + c * d` in the requested direction.
    ///
    /// # Errors
    ///
    /// Rejects a fixed-point overflow after rounding.
    fn try_mul_add_mul_round(
        &self,
        b: &Self,
        c: &Self,
        d: &Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError>;

    /// Compute `self * b - c * d` in the requested direction.
    ///
    /// # Errors
    ///
    /// Rejects a fixed-point overflow after rounding.
    fn try_mul_sub_mul_round(
        &self,
        b: &Self,
        c: &Self,
        d: &Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError>;
}

/// Share the native condition-reporting implementation.
macro_rules! ieee {
    ($($t:ident),*) => {$(
        impl DecimalFused for $t {
            fn cmp_products(&self, b: &Self, c: &Self, d: &Self) -> Option<Ordering> {
                self.cmp_products(b, c, d)
            }

            fn try_mul_add_mul_round(
                &self,
                b: &Self,
                c: &Self,
                d: &Self,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                Ok(self.mul_add_mul_round(*b, *c, *d, mode).0)
            }

            fn try_mul_sub_mul_round(
                &self,
                b: &Self,
                c: &Self,
                d: &Self,
                mode: Rounding,
            ) -> Result<Self, ConversionError> {
                Ok(self.mul_sub_mul_round(*b, *c, *d, mode).0)
            }
        }
    )*};
}
ieee!(
    Bid32, Bid64, Bid96, Bid128, Bid256, Dpd32, Dpd64, Dpd96, Dpd128, Dpd256
);

/// Compact coefficients use the same guarded alignment as interchange words.
const fn compact([a, b, c, mut d]: [Decoded; 4], sub: bool, floor: bool) -> Value {
    d.neg ^= sub;
    Value::products(a, b, c, d, floor)
}

/// Fixed256 has a shared scale, so both products have the same exponent.
/// Each magnitude is at most 2^510. Their sum fits in 512 bits even when
/// all four raw inputs are the most negative signed value.
const fn wide([a, b, c, d]: [Value; 4], sub: bool, _floor: bool) -> Value {
    let x = product_256(a.m, b.m);
    let y = product_256(c.m, d.m);
    let left = a.neg ^ b.neg;
    let right = c.neg ^ d.neg ^ sub;
    let e = a.e + b.e;
    if e != c.e + d.e {
        return crate::fixed::fused_sum(
            Value::new(left, x, e),
            Value::new(right, y, c.e + d.e),
            false,
        );
    }
    if left == right {
        Value::new(left, x.wrapping_add(y), e)
    } else if !greater(y, x) {
        Value::new(left, x.wrapping_sub(y), e)
    } else {
        Value::new(right, y.wrapping_sub(x), e)
    }
}

/// Use the existing scale selection and narrowing of each destination.
macro_rules! fixed {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kernel:ident) => {
        impl$(<$(const $s: i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Compare the exact products without narrowing.
            pub const fn const_cmp_products(self, b: Self, c: Self, d: Self) -> Option<Ordering> {
                Some($kernel([self.fields(), b.fields(), c.fields(), d.fields()], true, false)
                    .compare_zero())
            }

            /// Compute `self * b + c * d` with one rounding.
            ///
            /// # Errors
            ///
            /// Rejects overflow after rounding.
            pub const fn checked_mul_add_mul(
                self, b: Self, c: Self, d: Self, mode: Rounding,
            ) -> Result<Self, ConversionError> {
                if let Some(z) = self.fitted_products(b, c, d, false, mode) {
                    return Ok(z);
                }
                let args = [self.fields(), b.fields(), c.fields(), d.fields()];
                Self::fit($kernel(args, false, matches!(mode, Rounding::Floor)), Some(mode))
            }

            /// Compute `self * b - c * d` with one rounding.
            ///
            /// # Errors
            ///
            /// Rejects overflow after rounding.
            pub const fn checked_mul_sub_mul(
                self, b: Self, c: Self, d: Self, mode: Rounding,
            ) -> Result<Self, ConversionError> {
                if let Some(z) = self.fitted_products(b, c, d, true, mode) {
                    return Ok(z);
                }
                let args = [self.fields(), b.fields(), c.fields(), d.fields()];
                Self::fit($kernel(args, true, matches!(mode, Rounding::Floor)), Some(mode))
            }
        }

        impl$(<$(const $s: i16),+>)? DecimalFused for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn cmp_products(&self, b: &Self, c: &Self, d: &Self) -> Option<Ordering> {
                self.const_cmp_products(*b, *c, *d)
            }

            fn try_mul_add_mul_round(
                &self, b: &Self, c: &Self, d: &Self, mode: Rounding,
            ) -> Result<Self, ConversionError> {
                self.checked_mul_add_mul(*b, *c, *d, mode)
            }

            fn try_mul_sub_mul_round(
                &self, b: &Self, c: &Self, d: &Self, mode: Rounding,
            ) -> Result<Self, ConversionError> {
                self.checked_mul_sub_mul(*b, *c, *d, mode)
            }
        }
    };
}
fixed!(Fixed32<S>, compact);
fixed!(Fixed64<S>, compact);
fixed!(Fixed96<S>, compact);
fixed!(Fixed128<S>, compact);
fixed!(Fixed256<S>, wide);
fixed!(Numeric<P,S> where P, wide);
fixed!(Scaled96, compact);
fixed!(Compact64, compact);
fixed!(Scaled128, compact);
fixed!(Scaled256, wide);
fixed!(DotNetDecimal, compact);

#[cfg(feature = "alloc")]
impl DecimalFused for Decimal {
    fn cmp_products(&self, b: &Self, c: &Self, d: &Self) -> Option<Ordering> {
        if [self, b, c, d].iter().any(|x| x.is_nan()) {
            return None;
        }
        let mut cx = Context::UNLIMITED;
        cx.product(self, b).partial_cmp(&cx.product(c, d))
    }

    fn try_mul_add_mul_round(
        &self,
        b: &Self,
        c: &Self,
        d: &Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        Ok(Context::UNLIMITED
            .with_rounding(mode)
            .mul_add_mul(self, b, c, d))
    }

    fn try_mul_sub_mul_round(
        &self,
        b: &Self,
        c: &Self,
        d: &Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        Ok(Context::UNLIMITED
            .with_rounding(mode)
            .mul_sub_mul(self, b, c, d))
    }
}
