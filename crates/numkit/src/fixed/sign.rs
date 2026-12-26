//! Sign operations and finite predicates for fixed-point values.
use super::{
    Compact64, DotNetDecimal, Fixed32, Fixed64, Fixed96, Fixed128, Fixed256, Numeric, Scaled96,
    Scaled128, Scaled256,
};
use crate::ConversionError;

/// All fixed-point formats are finite. Negating a signed minimum is
/// checked only when the requested sign differs from the stored one.
macro_rules! fixed {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)? $(, $raw:ident)?) => {
        impl$(<$(const $s:i16),+>)? $t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            $(
                /// Whether the coefficient is negative.
                pub const fn is_sign_negative(self) -> bool { self.$raw() < 0 }
            )?
            /// Fixed-point values are always finite.
            pub const fn is_finite(&self) -> bool { true }
            /// Fixed-point values cannot represent infinity.
            pub const fn is_infinite(&self) -> bool { false }
            /// Fixed-point values cannot represent NaN.
            pub const fn is_nan(&self) -> bool { false }
            /// Fixed-point values cannot represent signaling NaN.
            pub const fn is_signaling(&self) -> bool { false }
            /// Test for zero independently of sign and scale.
            pub const fn is_zero(&self) -> bool { self.inspect_zero() }
            /// Preserve the scale and clear the sign.
            ///
            /// # Errors
            ///
            /// Rejects a minimum coefficient without a positive counterpart.
            pub const fn checked_abs(self) -> Result<Self, ConversionError> {
                if self.is_sign_negative() { self.checked_neg() } else { Ok(self) }
            }
            /// Keep this magnitude and scale and take the other value's sign.
            ///
            /// # Errors
            ///
            /// Rejects a minimum coefficient when a positive result is requested.
            pub const fn checked_copy_sign(self, other: Self) -> Result<Self, ConversionError> {
                if self.is_sign_negative() == other.is_sign_negative() { Ok(self) } else { self.checked_neg() }
            }
        }
    };
}
fixed!(Fixed32<S>, raw);
fixed!(Fixed64<S>, raw);
fixed!(Fixed96<S>, raw);
fixed!(Fixed128<S>, raw);
fixed!(Fixed256<S>);
fixed!(Numeric<P,S> where P);
fixed!(Compact64, raw);
fixed!(Scaled96, raw);
fixed!(Scaled128, raw);
fixed!(Scaled256);
fixed!(DotNetDecimal);

/// Check the asymmetric endpoint and sign transfer over the full i128 domain.
#[cfg(kani)]
#[kani::proof]
fn signed_magnitude() {
    let n: i128 = kani::any();
    let sign: i128 = kani::any();
    let x = Fixed128::<2>::from_raw(n);
    let y = Fixed128::<2>::from_raw(sign);
    let want = if (n < 0) == (sign < 0) {
        Some(n)
    } else {
        n.checked_neg()
    };
    assert_eq!(x.checked_copy_sign(y).ok().map(Fixed128::raw), want);
    assert_eq!(x.checked_abs().ok().map(Fixed128::raw), n.checked_abs());
}

/// A sign change cannot alter the quantum or the 96 magnitude bits.
#[cfg(kani)]
#[kani::proof]
fn decimal_sign_bit() {
    let bits: [u32; 4] = kani::any();
    if let Ok(x) = DotNetDecimal::from_bits(bits) {
        let mut expected = bits;
        expected[3] ^= 1 << 31;
        assert_eq!(x.checked_neg().map(DotNetDecimal::to_bits), Ok(expected));
    }
}
