//! Concrete conversion paths for constant expressions.
use crate::{
    Bid32, Bid64, Bid96, Bid128, Bid256, Bits256, Compact64, ConversionError, DotNetDecimal, Dpd32,
    Dpd64, Dpd96, Dpd128, Dpd256, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Kind, Numeric,
    Rounding, Scaled96, Scaled128, Scaled256,
    bounded::{Value, scale_256},
    interchange::Fields,
    traits::decompose::formats,
};

/// An exact, unpacked operand for constant expressions across bounded types.
///
/// Create this with the source's `const_operand()`. The destination applies
/// its own scale and precision once. At run time [`crate::DecimalConvert`]
/// also accepts arbitrary precision inputs when allocation is enabled.
///
/// ```
/// use decimal::{ConversionError, Fixed64, Numeric, Rounding};
/// const MILLS: Fixed64<3> = Fixed64::from_raw(12345);
/// const CENTS: Result<Numeric<8,2>, ConversionError> =
///     Numeric::const_from_rounded(MILLS.const_operand(), Rounding::HalfEven);
/// assert_eq!(CENTS?, Numeric::from_i128(1234)?);
/// # Ok::<(), ConversionError>(())
/// ```
#[derive(Clone, Copy, Debug)]
pub struct ConstOperand(pub(crate) Fields);

impl ConstOperand {
    /// Every bounded input has a coefficient or diagnostic of at most four limbs.
    const fn new(x: Value, kind: Kind) -> Self {
        let [a, b, c, d, ..] = x.m.into_limbs();
        Self(Fields {
            neg: x.neg,
            kind,
            coeff: Bits256::from_limbs([a, b, c, d]),
            exp: x.e,
        })
    }

    /// Preserve the low diagnostic digits without rounding or quieting.
    pub(crate) const fn diagnostic(self, digits: u32) -> Fields {
        let mut v = self.0.wide();
        let high = v.cut(digits as i64).0;
        v.m = v.m.wrapping_sub(scale_256(high, digits));
        Self::new(v, self.0.kind).0
    }
}

/// Keep the trait and const paths on the same destination kernels.
macro_rules! bounded {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Capture the exact value, sign, quantum and any diagnostic.
            pub const fn const_operand(self) -> ConstOperand {
                bounded!(@source $kind, $t, self)
            }

            /// Convert a bounded operand without changing its numerical value.
            ///
            /// # Errors
            ///
            /// Rejects inexact values, overflow, unsupported specials and
            /// diagnostic payloads that cannot be represented.
            pub const fn const_from_exact(x:ConstOperand)->Result<Self,ConversionError>{
                bounded!(@exact $kind, x)
            }

            /// Round a bounded operand directly to this destination.
            ///
            /// # Errors
            ///
            /// Fixed-point formats reject nonfinite values and overflow.
            pub const fn const_from_rounded(x:ConstOperand,mode:Rounding)->Result<Self,ConversionError>{
                bounded!(@round $kind, x,mode)
            }
        }
    };
    (@source ieee,$t:ident,$x:ident) => {{
        let v = $x.fields();
        ConstOperand::new(v.wide(),v.kind)
    }};
    (@source fixed, Fixed256,$x:ident) => { ConstOperand::new($x.fields(),Kind::Finite) };
    (@source fixed, Numeric,$x:ident) => { ConstOperand::new($x.fields(),Kind::Finite) };
    (@source scaled, Scaled256,$x:ident) => { ConstOperand::new($x.fields(),Kind::Finite) };
    (@source $kind:ident,$t:ident,$x:ident) => { ConstOperand::new($x.fields().wide(),Kind::Finite) };
    (@exact ieee,$x:ident) => { Self::exact_wide($x.0) };
    (@exact $kind:ident,$x:ident) => { bounded!(@fixed $x,None) };
    (@round ieee,$x:ident,$r:ident) => { Ok(Self::const_from_with_status($x,$r).0) };
    (@round $kind:ident,$x:ident,$r:ident) => { bounded!(@fixed $x,Some($r)) };
    (@fixed $x:ident,$mode:expr) => {
        if matches!($x.0.kind,Kind::Finite) {
            Self::fit($x.0.wide(),$mode)
        } else { Err(ConversionError::NonFinite) }
    };
}
formats!(bounded);
