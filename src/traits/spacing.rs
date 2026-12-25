//! Spacing and random access on the ordered set of finite decimal values.

use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Compact64, ConversionError, DotNetDecimal, Dpd32, Dpd64,
    Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
    bounded::{Value, Wide, digits, div_small, greater, last_digit, product_256, scale_256},
    traits::{
        decompose::formats,
        integer::{divide, extend},
    },
};
#[cfg(feature = "alloc")]
use crate::{Context, Decimal, Small};

/// Unsigned distance in representable values. A full Scaled256 traversal
/// requires more than 256 bits. The extra limbs keep all counts exact.
pub type Ulps = ruint::aliases::U512;

/// Spacing of distinct finite values, counting both zeros once. Cohorts
/// (equal values with different exponents) have the same rank. A step
/// landing on zero keeps the sign of the side it approached from.
/// The arbitrary-precision type uses the default context's finite grid.
/// Off-grid inputs are rejected for grid operations. Quantum reads only
/// the stored exponent.
///
/// ```
/// use decimal::d64;
/// let x = "1.00".parse::<d64>()?;
/// assert_eq!(x.quantum()?, "0.01".parse::<d64>()?);
/// assert_eq!(x.spacing_up()?, "1e-15".parse::<d64>()?);
/// assert_eq!(x.spacing_down()?, "1e-16".parse::<d64>()?);
/// assert_eq!(x.next_up_by(1)?, x.next_up());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub trait DecimalSpacing: Sized {
    /// Positive unit at the stored exponent.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs.
    fn try_quantum(&self) -> Result<Self, ConversionError>;
    /// Unit at the finest exponent representing this value. At zero
    /// this is the smallest positive value. Defined even at finite endpoints.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite and off-grid inputs.
    fn try_ulp(&self) -> Result<Self, ConversionError>;
    /// Positive gap to the next greater finite value.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite or off-grid inputs and the largest finite value.
    fn try_spacing_up(&self) -> Result<Self, ConversionError>;
    /// Positive gap to the next smaller finite value.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite or off-grid inputs and the smallest finite value.
    fn try_spacing_down(&self) -> Result<Self, ConversionError>;
    /// Absolute number of steps between two finite values.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite and off-grid inputs.
    fn try_ulp_distance(&self, other: &Self) -> Result<Ulps, ConversionError>;
    /// Move n distinct values toward positive infinity.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite or off-grid inputs and steps outside the finite range.
    fn try_next_up_by(&self, n: u128) -> Result<Self, ConversionError>;
    /// Move n distinct values toward negative infinity.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite or off-grid inputs and steps outside the finite range.
    fn try_next_down_by(&self, n: u128) -> Result<Self, ConversionError>;
    /// Move up by a full-width distance.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite or off-grid inputs and steps outside the finite range.
    fn try_next_up_by_wide(&self, n: Ulps) -> Result<Self, ConversionError>;
    /// Move down by a full-width distance.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite or off-grid inputs and steps outside the finite range.
    fn try_next_down_by_wide(&self, n: Ulps) -> Result<Self, ConversionError>;
}

/// Each sign has its own coefficient bound for two's-complement types.
#[derive(Clone, Copy)]
struct Grid {
    /// Minimum exponent (finest quantum).
    tiny: i64,
    /// Largest exponent of a fully populated coefficient.
    top: i64,
    /// Absolute negative endpoint coefficient.
    negative: Wide,
    /// Positive endpoint coefficient.
    positive: Wide,
}

impl Grid {
    /// Limit for the given side of zero.
    const fn limit(self, neg: bool) -> Wide {
        if neg { self.negative } else { self.positive }
    }

    /// Use the finest cohort without exceeding the sign-specific range.
    /// Matching the limit's digit count needs at most one correction.
    const fn dense(self, v: Value) -> Value {
        if v.exact_zero() {
            return Value { e: self.tiny, ..v };
        }
        let limit = self.limit(v.neg);
        let room = digits(limit) - digits(v.m);
        let mut shift = if v.e - self.tiny < room {
            v.e - self.tiny
        } else {
            room
        };
        let mut m = scale_256(v.m, shift as u32);
        if greater(m, limit) {
            shift -= 1;
            m = div_small(m, 10).0;
        }
        Value::new(v.neg, m, v.e - shift)
    }

    /// At the finest exponent all coefficients are distinct. At each
    /// higher exponent the first floor(limit/10) already occur below.
    const fn rank(self, v: Value) -> Wide {
        let v = self.dense(v);
        let max = self.limit(v.neg);
        let width = max.wrapping_sub(div_small(max, 10).0);
        v.m.wrapping_add(product_256(width, extend((v.e - self.tiny) as u128)))
    }

    /// Invert rank in a single division, independent of the jump size.
    const fn at(self, neg: bool, rank: Wide) -> Result<Value, ConversionError> {
        let max = self.limit(neg);
        if !greater(rank, max) {
            return Ok(Value::new(neg, rank, self.tiny));
        }
        let low = div_small(max, 10).0;
        let width = max.wrapping_sub(low);
        let rest = rank.wrapping_sub(max);
        if greater(
            rest,
            product_256(width, extend((self.top - self.tiny) as u128)),
        ) {
            return Err(ConversionError::Range);
        }
        let (bands, offset) = divide(rest.wrapping_sub(Wide::ONE), width);
        let [k, ..] = bands.into_limbs();
        Ok(Value::new(
            neg,
            low.wrapping_add(Wide::ONE).wrapping_add(offset),
            self.tiny + 1 + k as i64,
        ))
    }

    /// Zero has one rank, so crossing it requires no extra adjustment.
    const fn distance(self, a: Value, b: Value) -> Wide {
        let x = self.rank(a);
        let y = self.rank(b);
        if a.neg != b.neg {
            x.wrapping_add(y)
        } else if greater(x, y) {
            x.wrapping_sub(y)
        } else {
            y.wrapping_sub(x)
        }
    }

    /// Add or subtract a magnitude and select the destination side.
    const fn jump(self, v: Value, down: bool, n: Wide) -> Result<Value, ConversionError> {
        let r = self.rank(v);
        if down == v.neg {
            match r.checked_add(n) {
                Some(dest) => self.at(v.neg, dest),
                None => Err(ConversionError::Range),
            }
        } else if greater(n, r) {
            self.at(!v.neg, n.wrapping_sub(r))
        } else {
            self.at(v.neg, r.wrapping_sub(n))
        }
    }

    /// Crossing a band boundary changes the coefficient from M to
    /// floor(M/10)+1 at the next exponent. The gap is 10-(M mod 10)
    /// finer units, which can exceed one for binary coefficient bounds.
    const fn gap(self, v: Value, down: bool) -> Result<Value, ConversionError> {
        let v = self.dense(v);
        let max = self.limit(v.neg);
        let edge = if down == v.neg {
            if greater(max, v.m) {
                return Ok(Value::new(false, Wide::ONE, v.e));
            }
            if v.e == self.top {
                return Err(ConversionError::Range);
            }
            v.e
        } else {
            let first = div_small(max, 10).0.wrapping_add(Wide::ONE);
            if v.e == self.tiny || greater(v.m, first) {
                return Ok(Value::new(false, Wide::ONE, v.e));
            }
            v.e - 1
        };
        Ok(Value::new(
            false,
            extend(10 - last_digit(max) as u128),
            edge,
        ))
    }
}

/// Forward shared operations to the inherent methods.
macro_rules! api {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, [$($c:tt)?]) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Positive unit at the finest exponent representing this value.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite or off-grid values.
            pub $($c)? fn ulp(&self) -> Result<Self,ConversionError> {
                let x = match self.grid_input() { Ok(v) => v,Err(e) => return Err(e) };
                Self::grid_output(Ok(Value::new(false,Wide::ONE,Self::GRID.dense(x).e)))
            }
            /// Positive gap to the next greater finite value.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite or off-grid values and the upper endpoint.
            pub $($c)? fn spacing_up(&self) -> Result<Self,ConversionError> {
                let x = match self.grid_input() { Ok(v) => v,Err(e) => return Err(e) };
                Self::grid_output(Self::GRID.gap(x,false))
            }
            /// Positive gap to the next smaller finite value.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite or off-grid values and the lower endpoint.
            pub $($c)? fn spacing_down(&self) -> Result<Self,ConversionError> {
                let x = match self.grid_input() { Ok(v) => v,Err(e) => return Err(e) };
                Self::grid_output(Self::GRID.gap(x,true))
            }
            /// Absolute distance, counting each distinct value once.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite or off-grid inputs.
            pub $($c)? fn ulp_distance(&self, other:&Self) -> Result<Ulps,ConversionError> {
                match (self.grid_input(),other.grid_input()) {
                    (Ok(a),Ok(b)) => Ok(Self::GRID.distance(a,b)),
                    (Err(e),_) | (_,Err(e)) => Err(e),
                }
            }
            /// Move up by n distinct finite values.
            ///
            /// # Errors
            ///
            /// Rejects invalid inputs and jumps outside the finite range.
            pub $($c)? fn next_up_by(&self,n:u128) -> Result<Self,ConversionError> {
                self.next_up_by_wide(extend(n))
            }
            /// Move down by n distinct finite values.
            ///
            /// # Errors
            ///
            /// Rejects invalid inputs and jumps outside the finite range.
            pub $($c)? fn next_down_by(&self,n:u128) -> Result<Self,ConversionError> {
                self.next_down_by_wide(extend(n))
            }
            /// Move up by a full-width distance.
            ///
            /// # Errors
            ///
            /// Rejects invalid inputs and jumps outside the finite range.
            pub $($c)? fn next_up_by_wide(&self,n:Ulps) -> Result<Self,ConversionError> {
                let x = match self.grid_input() { Ok(v) => v,Err(e) => return Err(e) };
                if n.bit_len()==0 { return Ok(self.unchanged()); }
                Self::grid_output(Self::GRID.jump(x,false,n))
            }
            /// Move down by a full-width distance.
            ///
            /// # Errors
            ///
            /// Rejects invalid inputs and jumps outside the finite range.
            pub $($c)? fn next_down_by_wide(&self,n:Ulps) -> Result<Self,ConversionError> {
                let x = match self.grid_input() { Ok(v) => v,Err(e) => return Err(e) };
                if n.bit_len()==0 { return Ok(self.unchanged()); }
                Self::grid_output(Self::GRID.jump(x,true,n))
            }
        }
        impl$(<$(const $s:i16),+>)? DecimalSpacing for $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            fn try_quantum(&self) -> Result<Self,ConversionError> { self.quantum() }
            fn try_ulp(&self) -> Result<Self,ConversionError> { self.ulp() }
            fn try_spacing_up(&self) -> Result<Self,ConversionError> { self.spacing_up() }
            fn try_spacing_down(&self) -> Result<Self,ConversionError> { self.spacing_down() }
            fn try_ulp_distance(&self, other:&Self) -> Result<Ulps,ConversionError> { self.ulp_distance(other) }
            fn try_next_up_by(&self,n:u128) -> Result<Self,ConversionError> { self.next_up_by(n) }
            fn try_next_down_by(&self,n:u128) -> Result<Self,ConversionError> { self.next_down_by(n) }
            fn try_next_up_by_wide(&self,n:Ulps) -> Result<Self,ConversionError> { self.next_up_by_wide(n) }
            fn try_next_down_by_wide(&self,n:Ulps) -> Result<Self,ConversionError> { self.next_down_by_wide(n) }
        }
    };
}

/// Concrete storage bounds are constants, including asymmetric endpoints.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Finite storage limits for this type.
            const GRID:Grid = Grid {
                tiny:bounded!(@tiny $kind $(, $($s),+)?), top:Self::TOP_EXP,
                negative:match Self::MIN.finite_value() { Some(v)=>v.m,None=>Wide::ZERO },
                positive:match Self::MAX.finite_value() { Some(v)=>v.m,None=>Wide::ZERO },
            };
            /// Zero steps keep the raw encoding.
            const fn unchanged(&self) -> Self { *self }
            /// Every finite value already belongs to this format's grid.
            const fn grid_input(&self) -> Result<Value,ConversionError> {
                match self.finite_value() { Some(v)=>Ok(v),None=>Err(ConversionError::NonFinite) }
            }
            /// Exact conversion from an in-range point or gap.
            const fn grid_output(v:Result<Value,ConversionError>) -> Result<Self,ConversionError> {
                match v { Ok(x)=>Self::from_value(x),Err(e)=>Err(e) }
            }
            /// Positive unit at the stored exponent.
            ///
            /// # Errors
            ///
            /// Rejects nonfinite inputs.
            pub const fn quantum(&self) -> Result<Self,ConversionError> {
                let Some(v) = self.finite_value() else { return Err(ConversionError::NonFinite) };
                Self::from_value(Value::new(false,Wide::ONE,v.e))
            }
        }
        api!($t$(<$($s),+>)? $(where $prec)?,[const]);
    };
    (@tiny fixed,$p:ident,$s:ident) => { -($s as i64) };
    (@tiny fixed,$s:ident) => { -($s as i64) };
    (@tiny scaled) => { -(Self::MAX_SCALE as i64) };
    (@tiny dotnet) => { -28 };
    (@tiny ieee) => { Self::EMIN - Self::DIGITS as i64 + 1 };
}
formats!(bounded);

#[cfg(feature = "alloc")]
api!(Decimal, []);

#[cfg(feature = "alloc")]
impl Decimal {
    /// Same precision and finite exponent limits as DecimalFloat.
    const GRID: Grid = {
        let cx = Context::DEFAULT;
        let max = extend(10u128.pow(cx.precision() as u32) - 1);
        Grid {
            tiny: cx.etiny(),
            top: cx.emax - cx.precision() as i64 + 1,
            negative: max,
            positive: max,
        }
    };

    /// Preserve the original cohort for a zero step.
    fn unchanged(&self) -> Self {
        self.clone()
    }

    /// Admit any cohort that has an exact representation in the default grid.
    fn grid_input(&self) -> Result<Value, ConversionError> {
        if !self.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if self.is_zero() {
            return Ok(Value::new(self.neg, Wide::ZERO, 0));
        }
        if self.adjusted() > Context::DEFAULT.emax || self.adjusted() < Self::GRID.tiny {
            return Err(ConversionError::Range);
        }
        let x = self.reduce()?;
        if x.exp < Self::GRID.tiny || x.precision() > Context::DEFAULT.precision() {
            return Err(ConversionError::Inexact);
        }
        let m = extend(x.mantissa().ok_or(ConversionError::Inexact)?);
        let e = x.exp.min(Self::GRID.top);
        Ok(Value::new(x.neg, scale_256(m, (x.exp - e) as u32), e))
    }
    /// The default 16-digit grid fits into the inline coefficient.
    fn grid_output(v: Result<Value, ConversionError>) -> Result<Self, ConversionError> {
        let x = v?;
        Ok(Self::raw(x.neg, Small(x.m.wrapping_to()), x.e))
    }
    /// Positive unit at the stored exponent, independent of context.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs.
    pub const fn quantum(&self) -> Result<Self, ConversionError> {
        if self.is_finite() {
            Ok(Self::raw(false, Small(1), self.exp))
        } else {
            Err(ConversionError::NonFinite)
        }
    }
}
