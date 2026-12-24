//! Runtime scales for signed four-word coefficients.
use core::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    str::FromStr,
};

use ruint::{Uint, aliases::U256};

use super::{
    Fixed256, Scaled128, fit,
    kernel::{ratio_limbs, rescaled, wide},
    products::product,
    scaled::{candidate, clamp_scale, compare_coefficients, remainder, runtime},
};
#[cfg(feature = "alloc")]
use crate::Decimal;
use crate::{
    ConversionError, Rounding,
    bounded::{Value, Wide, power, ten},
    limbs::{self, Term},
    literal,
};

/// A signed 256-bit coefficient times ten raised to the negative scale.
/// Equality and hashing ignore trailing decimal zeros. Each value occupies
/// 36 bytes including the scale. Use [`Self::raw`] for portable limb order.
///
/// ```
/// use decimal::{Scaled128, Scaled256};
/// let price = Scaled128::new(125, 2);
/// let total: Scaled256 = price.checked_widening_mul(Scaled128::new(12, 0))?;
/// assert_eq!(total.to_string(), "15.00");
/// # Ok::<(), decimal::ConversionError>(())
/// ```
#[derive(Clone, Copy, Default)]
#[cfg_attr(feature = "diesel", derive(diesel::expression::AsExpression, diesel::deserialize::FromSqlRow), diesel(sql_type = diesel::sql_types::Numeric))]
pub struct Scaled256 {
    /// Least significant word first, native byte order within each word.
    /// Byte storage avoids the trailing padding of an aligned u64 array.
    coefficient: [[u8; 8]; 4],
    /// Signed decimal places.
    scale: i32,
}

const _: () = assert!(size_of::<Scaled256>() == 36);

impl fmt::Debug for Scaled256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Scaled256")
            .field("coefficient", &self.fixed())
            .field("scale", &self.scale)
            .finish()
    }
}

impl Scaled128 {
    /// Preserve all product digits and the exact sum of scales.
    ///
    /// # Errors
    ///
    /// Rejects a scale sum outside the i32 range, even for zero.
    pub const fn checked_widening_mul(self, b: Self) -> Result<Scaled256, ConversionError> {
        let Some(scale) = self.scale().checked_add(b.scale()) else {
            return Err(ConversionError::Range);
        };
        Scaled256::at(Value::product(self.fields(), b.fields()), scale, None)
    }
}

runtime!(Scaled256, 77, i32, 4, 255, mixed_sum);

impl Scaled256 {
    /// Most negative representable number.
    pub const MIN: Self = Self::new(Fixed256::<0>::MIN.raw(), i32::MIN);
    /// Largest representable number.
    pub const MAX: Self = Self::new(Fixed256::<0>::MAX.raw(), i32::MIN);
    /// Zero at scale zero.
    pub const ZERO: Self = Self::from_i128(0, 0);
    /// Construct from little-endian two's-complement limbs and a decimal scale.
    pub const fn new(words: [u64; 4], scale: i32) -> Self {
        let [a, b, c, d] = words;
        Self {
            coefficient: [
                a.to_ne_bytes(),
                b.to_ne_bytes(),
                c.to_ne_bytes(),
                d.to_ne_bytes(),
            ],
            scale,
        }
    }
    /// Sign-extend the coefficient without rescaling.
    pub const fn from_i128(coefficient: i128, scale: i32) -> Self {
        Self::new(Fixed256::<0>::from_i128(coefficient).raw(), scale)
    }
    /// Reuse the fixed-width coefficient kernels without storing their alignment.
    const fn fixed(self) -> Fixed256<0> {
        Fixed256::from_raw(self.coefficient())
    }
    /// Little-endian two's-complement coefficient words.
    pub const fn coefficient(self) -> [u64; 4] {
        let [a, b, c, d] = self.coefficient;
        [
            u64::from_ne_bytes(a),
            u64::from_ne_bytes(b),
            u64::from_ne_bytes(c),
            u64::from_ne_bytes(d),
        ]
    }
    /// Alias for [`Self::coefficient`].
    pub const fn raw(self) -> [u64; 4] {
        self.coefficient()
    }
    /// Signed number of decimal places.
    pub const fn scale(self) -> i32 {
        self.scale
    }
    /// Sign bit of the coefficient.
    pub const fn is_sign_negative(self) -> bool {
        self.fixed().is_sign_negative()
    }
    /// Negate while preserving the quantum.
    ///
    /// # Errors
    ///
    /// Rejects the minimum coefficient.
    #[inline]
    pub const fn checked_neg(self) -> Result<Self, ConversionError> {
        match self.fixed().checked_neg() {
            Ok(coefficient) => Ok(Self::new(coefficient.raw(), self.scale)),
            Err(e) => Err(e),
        }
    }
    /// Scale only the coarser operand. Even the largest magnitude times
    /// 10^76 fits the 512-bit product. No nonzero coefficient fits at 77.
    #[inline]
    const fn expand(self, gap: u32) -> Option<Fixed256<0>> {
        let x = self.fixed();
        if gap > 76 {
            return if x.magnitude().bit_len() == 0 {
                Some(x)
            } else {
                None
            };
        }
        let [a, b, c, d, ..] = power(gap as usize).into_limbs();
        let m = x.magnitude().widening_mul(U256::from_limbs([a, b, c, d]));
        match Fixed256::narrow(m, x.is_sign_negative()) {
            Ok(z) => Some(z),
            Err(_) => None,
        }
    }

    /// Keep the equal-scale operation independent of the widening multiply.
    #[inline]
    const fn direct_sum(self, b: Self, subtract: bool) -> Option<Self> {
        if self.scale != b.scale {
            return None;
        }
        Self::sum_at(self.fixed(), b.fixed(), self.scale, subtract)
    }

    /// Expand only the coarser coefficient and retain the finer scale.
    #[inline]
    const fn mixed_sum(self, b: Self, subtract: bool) -> Option<Self> {
        let gap = self.scale.abs_diff(b.scale);
        if self.scale < b.scale {
            let Some(x) = self.expand(gap) else {
                return None;
            };
            Self::sum_at(x, b.fixed(), b.scale, subtract)
        } else {
            let Some(y) = b.expand(gap) else { return None };
            Self::sum_at(self.fixed(), y, self.scale, subtract)
        }
    }

    /// Apply signed addition or subtraction after both inputs are aligned.
    #[inline]
    const fn sum_at(x: Fixed256<0>, y: Fixed256<0>, scale: i32, subtract: bool) -> Option<Self> {
        let n = if subtract {
            x.checked_sub(y)
        } else {
            x.checked_add(y)
        };
        match n {
            Ok(z) => Some(Self::new(z.raw(), scale)),
            Err(_) => None,
        }
    }
    /// Return the low half and a mask that vanishes exactly when the
    /// upper half is its sign extension.
    #[inline]
    const fn short(self) -> (i128, u64) {
        let [a, b, c, d] = self.raw();
        let x = (b as i128) << 64 | a as i128;
        let sign = (x >> 127) as u64;
        (x, (c ^ sign) | (d ^ sign))
    }

    /// Sign, magnitude and scale.
    const fn parts(self) -> (bool, [u64; 4], i64) {
        let x = self.fixed();
        let m = x.magnitude().into_limbs();
        (x.is_sign_negative(), m, self.scale as i64)
    }

    /// Pack a magnitude below 2^255 at a scale in range.
    const fn fitted(neg: bool, z: Option<fit::Fitted<4>>) -> Option<Self> {
        let Some((m, scale)) = z else { return None };
        let m = U256::from_limbs(m);
        let m = if neg { m.wrapping_neg() } else { m };
        Some(Self::new(m.into_limbs(), scale as i32))
    }

    /// Check a rounded magnitude against the signed range.
    const fn narrow_limbs(m: [u64; 8], neg: bool, scale: i32) -> Result<Self, ConversionError> {
        match Fixed256::<0>::narrow(Wide::from_limbs(m), neg) {
            Ok(z) => Ok(Self::new(z.raw(), scale)),
            Err(e) => Err(e),
        }
    }

    /// Input to generic operations.
    pub(crate) const fn fields(self) -> Value {
        let mut v = self.fixed().fields();
        v.e = -(self.scale as i64);
        v
    }
    /// Input to shared runtime scaling.
    const fn term(self) -> Value {
        self.fields()
    }
    /// Preserve an exact zero's scale.
    const fn zero_at(s: i32) -> Result<Self, ConversionError> {
        Ok(Self::from_i128(0, s))
    }
    /// Round from the original, including any guard and sticky information.
    const fn at(v: Value, scale: i32, mode: Option<Rounding>) -> Result<Self, ConversionError> {
        let coefficient = match Fixed256::<0>::finish_at(v, Fixed256::ZERO, mode, scale) {
            Ok(n) => n,
            Err(e) => return Err(e),
        };
        Ok(Self::new(coefficient.raw(), scale))
    }
    /// Keep the whole 4 by 4 product for a single rounding if either
    /// the signed coefficient or the preferred scale fails to fit.
    #[inline]
    const fn runtime_product(
        self,
        b: Self,
        mode: Option<Rounding>,
    ) -> Result<Self, ConversionError> {
        let ((x, high), (y, top)) = (self.short(), b.short());
        let (u, v) = (x as i64, y as i64);
        if high | top == 0
            && u as i128 == x
            && v as i128 == y
            && let Some(scale) = self.scale.checked_add(b.scale)
        {
            let m = u as i128 * v as i128;
            let (low, sign) = (m as u128, (m >> 127) as u64);
            let raw = [low as u64, (low >> 64) as u64, sign, sign];
            return Ok(Self::new(raw, scale));
        }
        self.rounded_product(b, mode)
    }

    /// Fit a product of any size. A separate function keeps its registers
    /// out of the short path.
    #[inline(never)]
    const fn rounded_product(
        self,
        b: Self,
        mode: Option<Rounding>,
    ) -> Result<Self, ConversionError> {
        let (x, y) = (self.fixed(), b.fixed());
        let neg = x.is_sign_negative() != y.is_sign_negative();
        let m = x.magnitude().widening_mul(y.magnitude());
        let scale = self.scale as i64 + b.scale as i64;
        if scale >= i32::MIN as i64
            && scale <= i32::MAX as i64
            && let Ok(z) = Fixed256::<0>::narrow(m, neg)
        {
            return Ok(Self::new(z.raw(), scale as i32));
        }
        let [a, b, c, d, e, f, g, h] = m.into_limbs();
        let p = ([a, b, c, d], [e, f, g, h]);
        if let Some(z) = Self::fitted(neg, fit::fit::<Self, 4>(neg, p, scale, mode)) {
            return Ok(z);
        }
        Self::fit(Value::new(neg, m, -scale), mode)
    }

    /// Multiply, rounding once if needed to fit the result.
    ///
    /// # Errors
    ///
    /// Rejects overflow.
    #[inline]
    pub const fn checked_mul(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        self.runtime_product(b, Some(mode))
    }
    /// Exact product at the finest compatible scale.
    ///
    /// # Errors
    ///
    /// Rejects inexactness and overflow.
    #[inline]
    pub const fn checked_mul_exact(self, b: Self) -> Result<Self, ConversionError> {
        self.runtime_product(b, None)
    }
    /// Fuse multiplication and addition, rounding only the sum.
    ///
    /// # Errors
    ///
    /// Rejects overflow of the result.
    pub const fn checked_mul_add(
        self,
        b: Self,
        c: Self,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        if let Some(z) = self.fitted_fma(b, c, mode) {
            return Ok(z);
        }
        let p = product(self.fields(), b.fields());
        Self::fit(fused_sum(p, c.fields(), false), Some(mode))
    }
    /// Preserve exact zero's scale and guard every nonzero ratio.
    const fn const_quotient(self, b: Self) -> Result<Value, ConversionError> {
        let (x, y) = (self.fields(), b.fields());
        if y.exact_zero() {
            return Err(ConversionError::DivisionByZero);
        }
        if x.exact_zero() {
            return Ok(Value::new(false, Wide::ZERO, x.e - y.e));
        }
        Ok(Value::guarded_quotient(x, y, 77))
    }
    /// Divide, retaining the preferred scale for terminating results.
    ///
    /// # Errors
    ///
    /// Rejects overflow or a zero divisor.
    pub const fn checked_div(self, b: Self, mode: Rounding) -> Result<Self, ConversionError> {
        self.const_div(b, mode)
    }
    /// Divide directly to a specified scale.
    ///
    /// # Errors
    ///
    /// Rejects overflow or a zero divisor.
    pub const fn checked_div_to(
        self,
        b: Self,
        scale: i32,
        mode: Rounding,
    ) -> Result<Self, ConversionError> {
        self.const_div_to(b, scale, mode)
    }
    /// Divide exactly.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor, inexactness or overflow.
    pub const fn checked_div_exact(self, b: Self) -> Result<Self, ConversionError> {
        self.const_div_exact(b)
    }
    /// Exact remainder with the dividend's sign.
    ///
    /// # Errors
    ///
    /// Rejects a zero divisor.
    pub fn checked_rem(self, b: Self) -> Result<Self, ConversionError> {
        if let Some(z) = self.fitted_remainder(b) {
            return Ok(z);
        }
        Self::fit(remainder(self.fields(), b.fields())?, None)
    }
    /// Equal leading positions limit the alignment distance to 76 digits.
    pub(crate) fn cmp_abs(self, b: Self) -> Ordering {
        let (x, y) = (self.fields(), b.fields());
        if x.m.is_zero() || y.m.is_zero() || x.e == y.e {
            return x.m.cmp(&y.m);
        }
        x.adjusted().cmp(&y.adjusted()).then_with(|| {
            let e = x.e.min(y.e);
            (x.m * ten((x.e - e) as usize)).cmp(&(y.m * ten((y.e - e) as usize)))
        })
    }
    #[cfg(feature = "alloc")]
    /// Fit an arbitrary coefficient at the preferred scale, retrying from
    /// the original value at the asymmetric signed boundary.
    fn convert(x: &Decimal, mode: Option<Rounding>) -> Result<Self, ConversionError> {
        if !x.is_finite() {
            return Err(ConversionError::NonFinite);
        }
        if x.is_zero() {
            return Self::zero_at(x.scale().clamp(i64::from(i32::MIN), i64::from(i32::MAX)) as i32);
        }
        let s = candidate(
            x.scale(),
            x.adjusted(),
            77,
            Self::MIN_SCALE,
            Self::MAX_SCALE,
        )?;
        let at = |scale| {
            Ok(Self::new(
                Fixed256::<0>::convert_at(x, mode, scale)?.raw(),
                scale,
            ))
        };
        match at(s) {
            Err(ConversionError::Range) if s > i32::MIN => at(s - 1),
            result => result,
        }
    }
    #[cfg(feature = "alloc")]
    /// Round an arbitrary decimal once to the finest fitting scale.
    ///
    /// # Errors
    ///
    /// Rejects nonfinite inputs and overflow.
    pub fn round_from(x: &Decimal, mode: Rounding) -> Result<Self, ConversionError> {
        Self::convert(x, Some(mode))
    }
}

/// Nine limbs fit the 157 aligned positions plus a carry.
type Aligned = Uint<576, 9>;

/// Append at most 19 decimal places per pass. The alignment bound keeps
/// the final carry inside the ninth limb.
const fn align(v: Value, e: i64) -> (Aligned, bool) {
    if v.exact_zero() {
        return (Aligned::ZERO, false);
    }
    let (m, tail, _) = v.cut(e - v.e);
    let [a, b, c, d, f, g, h, i] = m.into_limbs();
    let mut words = [a, b, c, d, f, g, h, i, 0];
    let mut n = v.e - e;
    while n > 0 {
        let k = if n > 19 { 19 } else { n };
        let power = 10u128.pow(k as u32);
        let mut carry = 0;
        let mut digits: &mut [u64] = &mut words;
        while let [digit, rest @ ..] = digits {
            let w = *digit as u128 * power + carry;
            *digit = w as u64;
            carry = w >> 64;
            digits = rest;
        }
        n -= k;
    }
    (Aligned::from_limbs(words), tail)
}

/// Above 512 bits the value has at least 155 digits. Drop four at once
/// to leave at most 154, still far more than the 77-digit destination.
const fn shrink(n: Aligned, mut e: i64, mut tail: bool) -> Value {
    let mut words = n.into_limbs();
    if n.bit_len() > 512 {
        let mut carry = 0;
        let mut digits: &mut [u64] = &mut words;
        while let [rest @ .., digit] = digits {
            let w = (carry << 64) | *digit as u128;
            *digit = (w / 10000) as u64;
            carry = w % 10000;
            digits = rest;
        }
        tail |= carry != 0;
        e += 4;
    }
    let [a, b, c, d, f, g, h, i, _] = words;
    Value {
        neg: false,
        m: Wide::from_limbs([a, b, c, d, f, g, h, i]),
        e,
        tail,
    }
}

/// The leading term has at most 154 digits. Keeping 157 positions
/// makes it exact. Only the smaller term can have a fractional tail,
/// in which case cancellation cannot consume the guard digits.
pub(crate) const fn fused_sum(a: Value, b: Value, floor: bool) -> Value {
    if a.m.bit_len() <= 256 && b.m.bit_len() <= 256 {
        return a.sum(b, floor);
    }
    let x_top = if a.exact_zero() {
        i64::MIN
    } else {
        a.adjusted()
    };
    let y_top = if b.exact_zero() {
        i64::MIN
    } else {
        b.adjusted()
    };
    let top = if x_top > y_top { x_top } else { y_top };
    let low = if a.e < b.e { a.e } else { b.e };
    let e = if low > top - 156 { low } else { top - 156 };
    let ((x, tx), (y, ty)) = (align(a, e), align(b, e));
    let (neg, n) = if a.neg == b.neg {
        (a.neg, x.wrapping_add(y))
    } else if let Some(diff) = x.checked_sub(y) {
        (
            a.neg,
            if ty {
                diff.wrapping_sub(Aligned::ONE)
            } else {
                diff
            },
        )
    } else {
        let diff = y.wrapping_sub(x);
        (
            b.neg,
            if tx {
                diff.wrapping_sub(Aligned::ONE)
            } else {
                diff
            },
        )
    };
    Value {
        neg: if n.bit_len() == 0 && !tx && !ty && a.neg != b.neg {
            floor
        } else {
            neg
        },
        ..shrink(n, e, tx || ty)
    }
}

impl Ord for Scaled256 {
    #[inline]
    fn cmp(&self, b: &Self) -> Ordering {
        let (x, hx) = self.short();
        let (y, hy) = b.short();
        if hx | hy == 0 {
            return compare_coefficients(x, self.scale, y, b.scale);
        }
        if self.scale == b.scale {
            return self.fixed().cmp(&b.fixed());
        }
        // A non-sign bit in the top nibble of the coarser operand
        // implies magnitude >= 2^252. Even one extra decimal place
        // puts it beyond the entire signed 256-bit interval.
        let first = self.scale < b.scale;
        let coarse = if first { self } else { b };
        let top = (coarse.raw()[3] as i64) >> 60;
        if !(-1..=0).contains(&top) {
            return if first == (top < 0) {
                Ordering::Less
            } else {
                Ordering::Greater
            };
        }
        let neg = self.is_sign_negative();
        b.is_sign_negative().cmp(&neg).then_with(|| {
            if neg {
                b.cmp_abs(*self)
            } else {
                self.cmp_abs(*b)
            }
        })
    }
}
impl PartialOrd for Scaled256 {
    fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
        Some(self.cmp(b))
    }
}
impl PartialEq for Scaled256 {
    fn eq(&self, b: &Self) -> bool {
        self.cmp(b).is_eq()
    }
}
impl Eq for Scaled256 {}
impl Hash for Scaled256 {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let mut v = self.fields();
        if v.m.is_zero() {
            v.e = 0
        } else {
            v.strip(76)
        }
        (v.neg, v.m, v.e).hash(state);
    }
}
impl fmt::Display for Scaled256 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        literal::finite(self.fields(), f, false)
    }
}
#[cfg(feature = "alloc")]
impl From<Scaled256> for Decimal {
    fn from(x: Scaled256) -> Self {
        let mut d = Self::from(x.fixed());
        d.exp = -i64::from(x.scale);
        d
    }
}
#[cfg(feature = "alloc")]
impl TryFrom<&Decimal> for Scaled256 {
    type Error = ConversionError;
    fn try_from(x: &Decimal) -> Result<Self, Self::Error> {
        Self::convert(x, None)
    }
}

/// Every signed bit pattern and quantum survives construction. The sign
/// test uses the signed high word, independent of the coefficient kernel.
#[cfg(kani)]
#[kani::proof]
fn scaled256_layout() {
    let words: [u64; 4] = kani::any();
    let scale: i32 = kani::any();
    let x = Scaled256::new(words, scale);
    assert_eq!(x.coefficient(), words);
    assert_eq!(x.scale(), scale);
    assert_eq!(x.is_sign_negative(), (words[3] as i64) < 0);
}

/// Every stored bit pattern is canonical, including the sign and scale.
#[cfg(kani)]
#[kani::proof]
fn scaled256_storage() {
    let x = Scaled256 {
        coefficient: kani::any(),
        scale: kani::any(),
    };
    let y = Scaled256::new(x.fixed().raw(), x.scale());
    assert_eq!(y.coefficient, x.coefficient);
    assert_eq!(y.scale, x.scale);
}

/// The signed add/sub contracts for Fixed256 apply unchanged to stored limbs.
#[cfg(kani)]
#[kani::proof]
#[kani::unwind(33)]
fn direct_sum_preserves_scale() {
    let (a, b, s, sub): ([u64; 4], [u64; 4], i32, bool) = kani::any();
    let (x, y) = (Fixed256::<0>::from_raw(a), Fixed256::<0>::from_raw(b));
    let want = if sub {
        x.checked_sub(y)
    } else {
        x.checked_add(y)
    };
    let got = Scaled256::new(a, s).direct_sum(Scaled256::new(b, s), sub);
    assert_eq!(
        got.map(|z| (z.raw(), z.scale())),
        want.ok().map(|z| (z.raw(), s))
    );
}

/// Exact sign extension is the criterion for using the short comparator.
#[cfg(kani)]
#[kani::proof]
fn short_sign_extension() {
    let words: [u64; 4] = kani::any();
    let scale = kani::any();
    let (low, mask) = Scaled256::new(words, scale).short();
    assert_eq!(mask == 0, Scaled256::from_i128(low, scale).raw() == words);
}
