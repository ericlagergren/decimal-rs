//! Compile-time support for `dec!`.
//!
//! The macro reads the token spelling directly. Its helpers strip digit
//! separators before the destination parser checks for an exact fit.

use crate::ConversionError;

/// Write a decimal literal that is checked at compile time.
///
/// Name the type after `as`. Without a type the result is an
/// arbitrary-precision `Decimal`, which needs the `alloc` feature.
///
/// ```
/// use numkit::{Fixed64, Numeric, d64, dec};
///
/// const FEE: Fixed64<2> = dec!(19.99 as Fixed64<2>);
/// assert_eq!(FEE.raw(), 1999);
/// assert_eq!(dec!(-1_250.50 as d64).to_string(), "-1250.50");
/// assert_eq!(dec!(6.02e23 as d64).to_string(), "6.02E+23");
/// assert_eq!(dec!(7 as Numeric<5, 2>).to_string(), "7.00");
/// ```
///
/// The digits never pass through a binary float. A literal that does not
/// fit exactly is a compile error instead of a rounded value. This one
/// has three decimal places:
///
/// ```compile_fail
/// use numkit::{Fixed64, dec};
/// let x = dec!(1.005 as Fixed64<2>);
/// ```
///
/// An untyped literal keeps its trailing zeros. The coefficient is limited
/// to 128 bits, or any 38 digits. Parse longer values at runtime.
#[cfg_attr(
    feature = "alloc",
    doc = r#"
```
use numkit::{Decimal, dec};

let rate = dec!(0.0750);
assert_eq!(rate.to_string(), "0.0750");
assert_eq!(dec!(200) * rate, Decimal::from(15));
```
"#
)]
#[macro_export]
macro_rules! dec {
    ($x:literal) => {
        $crate::dec!($x as $crate::Decimal)
    };
    ($x:literal as $t:ty) => {
        const {
            const SOURCE: &str = ::core::stringify!($x);
            const DIGITS: [u8; $crate::__dec::len(SOURCE)] = $crate::__dec::strip(SOURCE);
            <$t>::__dec(&DIGITS)
        }
    };
}

/// Digit separators, and the space that `stringify` can print after a minus
/// sign that came from another macro.
const fn skip(b: u8) -> bool {
    matches!(b, b'_' | b' ')
}

/// Length without separators.
#[must_use]
pub const fn len(s: &str) -> usize {
    let (mut bytes, mut n) = (s.as_bytes(), 0);
    while let [b, rest @ ..] = bytes {
        n += !skip(*b) as usize;
        bytes = rest;
    }
    n
}

/// Remove separators. Rust has already validated their positions.
#[must_use]
pub const fn strip<const N: usize>(s: &str) -> [u8; N] {
    let mut out = [0; N];
    let (mut bytes, mut unused) = (s.as_bytes(), out.as_mut_slice());
    while let [b, rest @ ..] = bytes {
        if !skip(*b)
            && let [dst, tail @ ..] = unused
        {
            *dst = *b;
            unused = tail;
        }
        bytes = rest;
    }
    out
}

/// The compiler reports this message at the literal.
#[expect(clippy::panic, reason = "runs only in constant evaluation")]
const fn reject(e: ConversionError) -> ! {
    match e {
        ConversionError::Inexact => panic!("decimal literal has too many digits for this type"),
        ConversionError::Range => panic!("decimal literal is out of range for this type"),
        _ => panic!("not a decimal literal"),
    }
}

/// Strings, prefixed integers and type suffixes are Rust literals too.
const fn text(digits: &[u8]) -> &str {
    match core::str::from_utf8(digits) {
        Ok(s) => s,
        Err(_) => reject(ConversionError::Invalid),
    }
}

/// Share the exact constant parser of every bounded type.
macro_rules! checked {
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident) => {
        impl$(<$(const $s:i16),+>)? crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            #[doc(hidden)]
            pub const fn __dec(digits: &[u8]) -> Self {
                match Self::const_parse_exact(text(digits)) {
                    Ok(x) => x,
                    Err(e) => reject(e),
                }
            }
        }
    };
}
crate::traits::decompose::formats!(checked);

#[cfg(feature = "alloc")]
impl crate::Decimal {
    #[doc(hidden)]
    pub const fn __dec(digits: &[u8]) -> Self {
        let Ok((crate::Kind::Finite, v)) = crate::literal::parse::parse(text(digits)) else {
            reject(ConversionError::Invalid)
        };
        if v.tail || v.m.bit_len() > 128 {
            reject(ConversionError::Range)
        }
        let [low, high, ..] = v.m.into_limbs();
        let coefficient = (high as u128) << 64 | low as u128;
        Self::raw(v.neg, crate::Small(coefficient), v.e)
    }
}
