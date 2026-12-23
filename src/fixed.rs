//! Fixed-scale integers and a variable-scale 96-bit coefficient.
//! Arithmetic is checked. A rounded quotient is computed from a full
//! remainder, never from an already-rounded decimal approximation.
use crate::{Coeff, Context, ConversionError as E, Decimal as D, Rounding, Small};
use core::{cmp::Ordering, fmt, str::FromStr};

pub(crate) fn signed(n: u128, neg: bool) -> Result<i128, E> {
    if neg && n == 1 << 127 {
        return Ok(i128::MIN);
    }
    let v = i128::try_from(n).map_err(|_| E::Range)?;
    Ok(if neg { -v } else { v })
}
#[inline]
fn quick(a: u128, b: u128, neg: bool, mode: Rounding) -> Result<u128, E> {
    if b == 0 {
        return Err(E::DivisionByZero);
    }
    crate::midpoint::rounded_div(a, b, neg, mode).ok_or(E::Range)
}
fn rounded(a: Coeff, b: Coeff, neg: bool, mode: Rounding) -> Result<u128, E> {
    if b == Small(0) {
        return Err(E::DivisionByZero);
    }
    let (q, r) = a.div_rem(&b);
    let Small(q) = q else { return Err(E::Range) };
    let inc = r != Small(0) && mode.increment(neg, (q % 10) as u8, r.cmp(&b.sub(&r)));
    q.checked_add(u128::from(inc)).ok_or(E::Range)
}
fn rescale(x: &D, scale: u8, r: Option<Rounding>) -> Result<u128, E> {
    if !x.is_finite() {
        return Err(E::NonFinite);
    }
    if x.is_zero() {
        return Ok(0);
    }
    let n = x.scale() - i64::from(scale);
    if x.adjusted() + i64::from(scale) > 38 {
        return Err(E::Range);
    }
    if n <= 0 {
        return match x.coeff.scale((-n) as usize) {
            Small(v) => Ok(v),
            _ => Err(E::Range),
        };
    }
    let (q, lost, half) = x.coeff.discard(n, false);
    let Small(q) = q else { return Err(E::Range) };
    if !lost {
        return Ok(q);
    }
    let inc = r.ok_or(E::Inexact)?.increment(x.neg, (q % 10) as u8, half);
    q.checked_add(u128::from(inc)).ok_or(E::Range)
}
/// Signed 64-bit integer in units of 10^(-S).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Fixed64<const S: u8>(i64);
/// Signed 96-bit integer in units of 10^(-S). Exactly 12 bytes.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Fixed96<const S: u8>([u32; 3]);
/// Signed 128-bit integer in units of 10^(-S).
#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Fixed128<const S: u8>(i128);
impl<const S: u8> Fixed64<S> {
    /// Constructs from a scaled integer, without rounding.
    pub const fn from_raw(x: i64) -> Self {
        Self(x)
    }
    /// Scaled signed coefficient.
    pub const fn raw(self) -> i64 {
        self.0
    }
    fn narrow(v: i128) -> Result<Self, E> {
        i64::try_from(v).map(Self).map_err(|_| E::Range)
    }
}
impl<const S: u8> Fixed96<S> {
    /// Constructs from a scaled integer, checking the signed 96-bit range.
    pub const fn from_raw(x: i128) -> Result<Self, E> {
        if x < -(1 << 95) || x >= 1 << 95 {
            return Err(E::Range);
        }
        Ok(Self([x as u32, (x >> 32) as u32, (x >> 64) as u32]))
    }
    /// Sign-extended scaled coefficient.
    pub const fn raw(self) -> i128 {
        self.0[0] as i128 | (self.0[1] as i128) << 32 | ((self.0[2] as i32) as i128) << 64
    }
    fn narrow(v: i128) -> Result<Self, E> {
        Self::from_raw(v)
    }
}
impl<const S: u8> Fixed128<S> {
    /// Constructs from a scaled integer, without rounding.
    pub const fn from_raw(x: i128) -> Self {
        Self(x)
    }
    /// Scaled signed coefficient.
    pub const fn raw(self) -> i128 {
        self.0
    }
    fn narrow(v: i128) -> Result<Self, E> {
        Ok(Self(v))
    }
}
macro_rules! fixed {
    ($name:ident) => {
        impl<const S: u8> $name<S> {
            /// Number of places after the decimal point.
            pub const SCALE: u8 = S;
            /// Converts, rounding to the requested scale.
            pub fn round_from(x: &D, mode: Rounding) -> Result<Self, E> {
                Self::narrow(signed(rescale(x, S, Some(mode))?, x.neg)?)
            }
            /// Exact checked addition.
            pub fn checked_add(self, rhs: Self) -> Result<Self, E> {
                Self::narrow(
                    i128::from(self.raw())
                        .checked_add(i128::from(rhs.raw()))
                        .ok_or(E::Range)?,
                )
            }
            /// Exact checked subtraction.
            pub fn checked_sub(self, rhs: Self) -> Result<Self, E> {
                Self::narrow(
                    i128::from(self.raw())
                        .checked_sub(i128::from(rhs.raw()))
                        .ok_or(E::Range)?,
                )
            }
            /// Multiplication with a full-width intermediate, then one rounding.
            pub fn checked_mul(self, rhs: Self, r: Rounding) -> Result<Self, E> {
                let (a, b) = (i128::from(self.raw()), i128::from(rhs.raw()));
                let neg = (a < 0) ^ (b < 0);
                if let (Some(m), Some(d)) = (
                    a.unsigned_abs().checked_mul(b.unsigned_abs()),
                    10u128.checked_pow(u32::from(S)),
                ) {
                    return Self::narrow(signed(quick(m, d, neg, r)?, neg)?);
                }
                let product = Small(a.unsigned_abs()).mul(&Small(b.unsigned_abs()));
                Self::narrow(signed(
                    rounded(product, Small(1).scale(S as usize), neg, r)?,
                    neg,
                )?)
            }
            /// Checked division with explicit rounding.
            pub fn checked_div(self, rhs: Self, r: Rounding) -> Result<Self, E> {
                let (a, b) = (i128::from(self.raw()), i128::from(rhs.raw()));
                let neg = (a < 0) ^ (b < 0);
                if let Some(m) = 10u128
                    .checked_pow(u32::from(S))
                    .and_then(|u| a.unsigned_abs().checked_mul(u))
                {
                    return Self::narrow(signed(quick(m, b.unsigned_abs(), neg, r)?, neg)?);
                }
                let q = rounded(
                    Small(a.unsigned_abs()).scale(S as usize),
                    Small(b.unsigned_abs()),
                    neg,
                    r,
                )?;
                Self::narrow(signed(q, neg)?)
            }
            /// Exact remainder with the sign of the dividend.
            pub fn checked_rem(self, rhs: Self) -> Result<Self, E> {
                let b = i128::from(rhs.raw());
                if b == 0 {
                    return Err(E::DivisionByZero);
                }
                Self::narrow(i128::from(self.raw()).wrapping_rem(b))
            }
        }
        impl<const S: u8> From<$name<S>> for D {
            fn from(x: $name<S>) -> Self {
                D::new(i128::from(x.raw()), i32::from(S))
            }
        }
        impl<const S: u8> TryFrom<&D> for $name<S> {
            type Error = E;
            fn try_from(x: &D) -> Result<Self, E> {
                Self::narrow(signed(rescale(x, S, None)?, x.neg)?)
            }
        }
        impl<const S: u8> FromStr for $name<S> {
            type Err = E;
            fn from_str(s: &str) -> Result<Self, E> {
                Self::try_from(&s.parse::<D>().map_err(|_| E::Invalid)?)
            }
        }
        impl<const S: u8> fmt::Display for $name<S> {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                D::from(*self).format_fixed(f)
            }
        }
        impl<const S: u8> PartialOrd for $name<S> {
            fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
                Some(self.cmp(b))
            }
        }
        impl<const S: u8> Ord for $name<S> {
            fn cmp(&self, b: &Self) -> Ordering {
                self.raw().cmp(&b.raw())
            }
        }
    };
}
fixed!(Fixed64);
fixed!(Fixed96);
fixed!(Fixed128);

/// A variable-scale decimal using the four-word layout of System.Decimal.GetBits.
///
/// The coefficient is unsigned and at most 96 bits. Scale is 0 through 28.
/// Parsing and TryFrom are exact. Arithmetic rounds ties to even if necessary.
#[derive(Clone, Copy, Debug, Default)]
#[repr(transparent)]
pub struct DotNetDecimal([u32; 4]);
impl DotNetDecimal {
    /// Maximum magnitude of the unscaled integer.
    pub const MAX_COEFFICIENT: u128 = (1 << 96) - 1;
    /// Constructs a decimal, preserving a possible negative zero.
    pub const fn new(negative: bool, coefficient: u128, scale: u8) -> Result<Self, E> {
        if coefficient > Self::MAX_COEFFICIENT || scale > 28 {
            return Err(E::Range);
        }
        Ok(Self([
            coefficient as u32,
            (coefficient >> 32) as u32,
            (coefficient >> 64) as u32,
            (negative as u32) << 31 | (scale as u32) << 16,
        ]))
    }
    /// Validates reserved bits and scale in low, middle, high, flags order.
    pub const fn from_bits(words: [u32; 4]) -> Result<Self, E> {
        if words[3] & 0x7f00_ffff != 0 || (words[3] >> 16) & 255 > 28 {
            return Err(E::Invalid);
        }
        Ok(Self(words))
    }
    /// Returns the low, middle, high and flags words.
    pub const fn to_bits(self) -> [u32; 4] {
        self.0
    }
    /// Unsigned 96-bit coefficient.
    pub const fn coefficient(self) -> u128 {
        self.0[0] as u128 | (self.0[1] as u128) << 32 | (self.0[2] as u128) << 64
    }
    /// Decimal places.
    pub const fn scale(self) -> u8 {
        (self.0[3] >> 16) as u8
    }
    /// Raw sign bit.
    pub const fn is_sign_negative(self) -> bool {
        self.0[3] >> 31 != 0
    }
    fn fit(x: &D, r: Option<Rounding>) -> Result<Self, E> {
        if !x.is_finite() {
            return Err(E::NonFinite);
        }
        let start = x.scale().clamp(0, 28) as u8;
        for s in (0..=start).rev() {
            match rescale(x, s, r) {
                Ok(m) if m <= Self::MAX_COEFFICIENT => return Self::new(x.neg, m, s),
                Err(E::Inexact) => return Err(E::Inexact),
                _ => {}
            }
        }
        Err(E::Range)
    }
    /// Converts with a single rounding at the finest scale that fits.
    pub fn round_from(x: &D, r: Rounding) -> Result<Self, E> {
        Self::fit(x, Some(r))
    }
    fn add_sub(self, b: Self, sub: bool) -> Result<Self, E> {
        let s = self.scale().max(b.scale());
        let scaled = |x: Self| -> Option<i128> {
            let v = x.coefficient() as i128;
            (if x.is_sign_negative() { -v } else { v })
                .checked_mul(10i128.pow(u32::from(s - x.scale())))
        };
        if let (Some(a), Some(b)) = (scaled(self), scaled(b)) {
            if let Some(z) = a.checked_add(if sub { -b } else { b }) {
                if z.unsigned_abs() <= Self::MAX_COEFFICIENT {
                    return Self::new(z < 0, z.unsigned_abs(), s);
                }
            }
        }
        let mut c = Context::UNLIMITED;
        let z = if sub {
            c.sub(&self.into(), &b.into())
        } else {
            c.add(&self.into(), &b.into())
        };
        Self::round_from(&z, Rounding::HalfEven)
    }
    /// Checked addition.
    pub fn checked_add(self, b: Self) -> Result<Self, E> {
        self.add_sub(b, false)
    }
    /// Checked subtraction.
    pub fn checked_sub(self, b: Self) -> Result<Self, E> {
        self.add_sub(b, true)
    }
    /// Checked multiplication.
    pub fn checked_mul(self, b: Self) -> Result<Self, E> {
        let m = Small(self.coefficient()).mul(&Small(b.coefficient()));
        let neg = self.is_sign_negative() ^ b.is_sign_negative();
        let s = self.scale() + b.scale();
        if let Small(n) = m {
            if n <= Self::MAX_COEFFICIENT && s <= 28 {
                return Self::new(neg, n, s);
            }
        }
        Self::round_from(&D::raw(neg, m, -i64::from(s)), Rounding::HalfEven)
    }
    /// Checked division. Trailing zeros stop at the preferred scale.
    pub fn checked_div(self, b: Self) -> Result<Self, E> {
        if b.coefficient() == 0 {
            return Err(E::DivisionByZero);
        }
        let neg = self.is_sign_negative() ^ b.is_sign_negative();
        let preferred = self.scale().saturating_sub(b.scale());
        let a = Small(self.coefficient());
        let d = Small(b.coefficient());
        if let Some((Small(q), places)) = a.terminating(b.coefficient()) {
            let scale = i32::from(self.scale()) - i32::from(b.scale()) + places as i32;
            if (0..=28).contains(&scale) && q <= Self::MAX_COEFFICIENT {
                return Self::new(neg, q, scale as u8);
            }
        }
        // An order estimate is at most one digit high. A 96-bit integer
        // has at most 29 decimal digits, so at most three scales need testing.
        let order =
            a.digits() as i32 - d.digits() as i32 + i32::from(b.scale()) - i32::from(self.scale());
        let start = (29 - order).clamp(0, 28) as u8;
        for s in (0..=start).rev() {
            let k = i32::from(s) + i32::from(b.scale()) - i32::from(self.scale());
            let q = rounded(
                a.scale(k.max(0) as usize),
                d.scale((-k).max(0) as usize),
                neg,
                Rounding::HalfEven,
            );
            if let Ok(mut m) = q {
                if m <= Self::MAX_COEFFICIENT {
                    let mut scale = s;
                    while scale > preferred && m % 10 == 0 {
                        m /= 10;
                        scale -= 1
                    }
                    return Self::new(neg, m, scale);
                }
            }
        }
        Err(E::Range)
    }
    /// Exact remainder.
    pub fn checked_rem(self, b: Self) -> Result<Self, E> {
        if b.coefficient() == 0 {
            return Err(E::DivisionByZero);
        }
        let mut c = Context::UNLIMITED;
        Self::try_from(&c.rem(&self.into(), &b.into()))
    }
}
impl From<DotNetDecimal> for D {
    fn from(x: DotNetDecimal) -> Self {
        Self::raw(
            x.is_sign_negative(),
            Small(x.coefficient()),
            -i64::from(x.scale()),
        )
    }
}
impl TryFrom<&D> for DotNetDecimal {
    type Error = E;
    fn try_from(x: &D) -> Result<Self, E> {
        Self::fit(x, None)
    }
}
impl FromStr for DotNetDecimal {
    type Err = E;
    fn from_str(s: &str) -> Result<Self, E> {
        Self::try_from(&s.parse::<D>().map_err(|_| E::Invalid)?)
    }
}
impl fmt::Display for DotNetDecimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        D::from(*self).format_fixed(f)
    }
}
impl PartialEq for DotNetDecimal {
    fn eq(&self, b: &Self) -> bool {
        self.cmp(b).is_eq()
    }
}
impl Eq for DotNetDecimal {}
impl PartialOrd for DotNetDecimal {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}
impl Ord for DotNetDecimal {
    fn cmp(&self, b: &Self) -> Ordering {
        D::from(*self)
            .partial_cmp(&D::from(*b))
            .unwrap_or(Ordering::Equal)
    }
}
