//! Decimal256 uses 23 declets or a 233-bit binary coefficient.
//! Keep the wider carrier out of the native arithmetic fast paths.

use core::{cmp::Ordering, fmt};

use Bits256 as U;
/// Raw 256-bit interchange word. Limb zero is least significant.
pub use ruint::aliases::U256 as Bits256;

use super::{Decoded, Format};
use crate::{
    ConversionError, Kind, Rounding, Status,
    bounded::{POWERS, Value, Wide, digits, last_digit, product_256, scale_256, ten},
    dpd::{DECODE, ENCODE},
};

/// Stored exponent bias, including gradual underflow.
const BIAS: i64 = 1_572_932;
/// High limb bit offset of the exponent continuation.
const SHIFT: u32 = 38;
/// Mask covering the tail in the most significant limb.
const TAIL: u64 = (1 << SHIFT) - 1;

/// Multiply an accumulated prefix by a thousand and append three digits.
#[expect(
    clippy::indexing_slicing,
    reason = "the loop traverses exactly the four limbs"
)]
const fn append(mut a: [u64; 4], d: u16) -> [u64; 4] {
    let mut carry = d as u128;
    let mut i = 0;
    while i < 4 {
        carry += a[i] as u128 * 1000;
        a[i] = carry as u64;
        carry >>= 64;
        i += 1;
    }
    a
}
/// Remove one group by long division, starting at the high limb.
#[expect(
    clippy::indexing_slicing,
    reason = "the loop traverses exactly the four limbs"
)]
const fn pop(mut a: [u64; 4]) -> ([u64; 4], usize) {
    let mut rem = 0u128;
    let mut i = 4;
    while i > 0 {
        i -= 1;
        let n = (rem << 64) | a[i] as u128;
        a[i] = (n / 1000) as u64;
        rem = n % 1000;
    }
    (a, rem as usize)
}
/// Largest coefficient with a given leading digit and 23 groups of nines.
pub(super) const fn maximum(lead: u64) -> U {
    let mut a = [lead, 0, 0, 0];
    let mut i = 0;
    while i < 23 {
        a = append(a, 999);
        i += 1;
    }
    U::from_limbs(a)
}
/// High limb of an interchange word.
pub(super) const fn high(x: U) -> u64 {
    x.as_limbs()[3]
}
/// Replace only the high limb.
pub(super) const fn header(x: U, h: u64) -> U {
    let [a, b, c, _] = x.into_limbs();
    U::from_limbs([a, b, c, h])
}
/// Noncanonical BID coefficients encode zero.
#[expect(
    clippy::indexing_slicing,
    reason = "the loop traverses exactly the four limbs"
)]
const fn bounded(x: U, max: U) -> U {
    let mut i = 4;
    while i > 0 {
        i -= 1;
        if x.as_limbs()[i] > max.as_limbs()[i] {
            return U::ZERO;
        }
        if x.as_limbs()[i] < max.as_limbs()[i] {
            break;
        }
    }
    x
}

/// Unpacked decimal256, including the full diagnostic field.
#[derive(Clone, Copy, Debug)]
pub struct Fields {
    /// Sign bit.
    pub(crate) neg: bool,
    /// Number class.
    pub(crate) kind: Kind,
    /// Unsigned magnitude or diagnostic.
    pub(crate) coeff: U,
    /// Stored quantum.
    pub(crate) exp: i64,
}
impl Fields {
    /// Largest canonical coefficient.
    pub(super) const MAX: U = maximum(9);
    /// Create a small finite integer with a specified quantum.
    pub(super) const fn finite(neg: bool, n: u128, exp: i64) -> Self {
        Self::new(neg, U::from_limbs([n as u64, (n >> 64) as u64, 0, 0]), exp)
    }
    /// Construct an already bounded finite number.
    pub(super) const fn new(neg: bool, coeff: U, exp: i64) -> Self {
        Self {
            neg,
            kind: Kind::Finite,
            coeff,
            exp,
        }
    }
    /// Special value without a diagnostic.
    pub(crate) const fn special(neg: bool, kind: Kind) -> Self {
        Self {
            kind,
            ..Self::new(neg, U::ZERO, 0)
        }
    }
    /// Decode native bits without converting through the other encoding.
    pub(super) const fn decode(bits: U, dpd: bool) -> Self {
        let h = high(bits);
        let neg = h >> 63 != 0;
        let comb = (h >> 58) & 31;
        if comb == 30 {
            return Self::special(neg, Kind::Infinite);
        }
        let nan = comb == 31;
        let kind = if !nan {
            Kind::Finite
        } else if h & (1 << 57) != 0 {
            Kind::Signaling
        } else {
            Kind::Quiet
        };
        let (coeff, exp) = if dpd {
            let (top, first) = if nan {
                (0, 0)
            } else if comb >= 24 {
                ((comb >> 1) & 3, 8 + (comb & 1))
            } else {
                (comb >> 3, comb & 7)
            };
            let mut a = [first, 0, 0, 0];
            let mut i = 23;
            while i > 0 {
                i -= 1;
                let group = bits.wrapping_shr(i * 10).as_limbs()[0] & 1023;
                #[expect(
                    clippy::indexing_slicing,
                    reason = "a ten-bit group indexes 1024 entries"
                )]
                let declet = DECODE[group as usize];
                a = append(a, declet);
            }
            (U::from_limbs(a), (top << 20) | ((h >> SHIFT) & 0xfffff))
        } else if nan {
            (bounded(header(bits, h & TAIL), maximum(0)), 0)
        } else if comb >= 24 {
            // The implicit high bit is already larger than every valid coefficient.
            (U::ZERO, (h >> 39) & 0x3fffff)
        } else {
            (
                bounded(header(bits, h & ((1 << 41) - 1)), Self::MAX),
                (h >> 41) & 0x3fffff,
            )
        };
        Self {
            neg,
            kind,
            coeff,
            exp: if nan { 0 } else { exp as i64 - BIAS },
        }
    }
    /// Pack canonical bits using the same declet tables as the smaller formats.
    pub(super) const fn encode(self, dpd: bool) -> U {
        let sign = (self.neg as u64) << 63;
        let special = match self.kind {
            Kind::Infinite => return header(U::ZERO, sign | (30 << 58)),
            Kind::Signaling => 63 << 57,
            Kind::Quiet => 31 << 58,
            Kind::Finite => 0,
        };
        let biased = (self.exp + BIAS) as u64;
        if !dpd {
            let h = if special == 0 { biased << 41 } else { special };
            return header(self.coeff, sign | h | high(self.coeff));
        }
        let mut a = self.coeff.into_limbs();
        let mut bits = U::ZERO;
        let mut i = 0;
        while i < 23 {
            let (q, r) = pop(a);
            a = q;
            #[expect(
                clippy::indexing_slicing,
                reason = "pop returns a remainder modulo 1000"
            )]
            let group = U::from_limbs([ENCODE[r] as u64, 0, 0, 0]);
            bits = bits.wrapping_add(group.wrapping_shl(i * 10));
            i += 1;
        }
        let msd = a[0];
        let top = biased >> 20;
        let comb = if msd < 8 {
            (top << 3) | msd
        } else {
            24 | (top << 1) | (msd & 1)
        };
        let h = if special != 0 {
            special
        } else {
            (comb << 58) | ((biased & 0xfffff) << SHIFT)
        };
        header(bits, sign | h | high(bits))
    }
    /// Exact term for the common arithmetic kernels.
    pub(crate) const fn wide(self) -> Value {
        let [a, b, c, d] = self.coeff.into_limbs();
        Value::new(
            self.neg,
            Wide::from_limbs([a, b, c, d, 0, 0, 0, 0]),
            self.exp,
        )
    }
    /// Return inline fields only if every digit fits.
    pub(crate) fn compact(self) -> Option<Decoded> {
        (self.coeff.bit_len() <= 128).then(|| Decoded {
            neg: self.neg,
            kind: self.kind,
            exp: self.exp,
            coeff: self.coeff.wrapping_to(),
        })
    }
    /// Number of digits of the significand or payload.
    pub(crate) const fn precision(self) -> usize {
        digits(self.wide().m) as usize
    }
    /// Test integrality without expanding positive exponents.
    pub(crate) fn integer(self) -> bool {
        self.kind == Kind::Finite && (self.exp >= 0 || !self.wide().cut(-self.exp).1)
    }
    /// Reject nonfinite and fractional operands during primitive conversion.
    pub(crate) fn integer_magnitude(self) -> Result<u128, ConversionError> {
        if self.kind != Kind::Finite {
            return Err(ConversionError::NonFinite);
        }
        self.wide().scaled(0, None)
    }
    /// Align only when the leading positions agree.
    pub(super) fn magnitude(self, b: Self) -> Ordering {
        if self.kind == Kind::Infinite || b.kind == Kind::Infinite {
            return (self.kind == Kind::Infinite).cmp(&(b.kind == Kind::Infinite));
        }
        if self.coeff.is_zero() || b.coeff.is_zero() || self.exp == b.exp {
            return self.coeff.cmp(&b.coeff);
        }
        let (x, y) = (self.wide(), b.wide());
        x.adjusted().cmp(&y.adjusted()).then_with(|| {
            let e = x.e.min(y.e);
            (x.m * ten((x.e - e) as usize)).cmp(&(y.m * ten((y.e - e) as usize)))
        })
    }
    /// Orders all representations, including signed zeros and NaN diagnostics.
    pub(crate) fn total_cmp(self, b: Self) -> Ordering {
        if self.neg != b.neg {
            return b.neg.cmp(&self.neg);
        }
        let c = match (self.kind >= Kind::Quiet, b.kind >= Kind::Quiet) {
            (true, true) => b.kind.cmp(&self.kind).then(self.coeff.cmp(&b.coeff)),
            (false, false) => self.magnitude(b).then(self.exp.cmp(&b.exp)),
            (x, y) => x.cmp(&y),
        };
        if self.neg { c.reverse() } else { c }
    }

    /// Numerical order collapses zeros and ignores different quantum exponents.
    pub(crate) fn compare(self, b: Self) -> Option<Ordering> {
        if self.kind >= Kind::Quiet || b.kind >= Kind::Quiet {
            return None;
        }
        if self.kind == Kind::Finite
            && b.kind == Kind::Finite
            && self.coeff.is_zero()
            && b.coeff.is_zero()
        {
            return Some(Ordering::Equal);
        }
        if self.neg != b.neg {
            return Some(b.neg.cmp(&self.neg));
        }
        let c = self.magnitude(b);
        Some(if self.neg { c.reverse() } else { c })
    }
}
impl From<Decoded> for Fields {
    fn from(x: Decoded) -> Self {
        Self {
            neg: x.neg,
            kind: x.kind,
            exp: x.exp,
            coeff: U::from(x.coeff),
        }
    }
}
impl Fields {
    /// Stream the coefficient or signed diagnostic without allocation.
    pub(crate) fn display(self, f: &mut fmt::Formatter<'_>, marker: Option<char>) -> fmt::Result {
        if self.kind != Kind::Finite {
            return crate::literal::special(
                self.kind,
                self.neg,
                self.coeff,
                !self.coeff.is_zero(),
                f,
            );
        }
        match marker {
            Some(ch) => crate::literal::scientific_finite(self.wide(), f, ch),
            None => crate::literal::finite(self.wide(), f, false),
        }
    }
    #[cfg(feature = "alloc")]
    /// Expand exactly for the opt-in arbitrary precision API.
    pub(super) fn decimal(self) -> crate::Decimal {
        if let Some(v) = self.compact() {
            return v.decimal();
        }
        crate::Decimal {
            neg: self.neg,
            kind: self.kind,
            exp: self.exp,
            coeff: num_bigint::BigUint::from_bytes_le(&self.coeff.to_le_bytes::<32>()).into(),
        }
    }
    #[cfg(feature = "alloc")]
    /// Checked bridge for the rounded arbitrary precision result.
    pub(super) fn from_rounded(x: &crate::Decimal) -> Option<Self> {
        if let Some(v) = Decoded::from_rounded(x) {
            return Some(v.into());
        }
        let coeff = U::try_from_le_slice(&x.coeff.big().to_bytes_le())?;
        Some(Self {
            neg: x.neg,
            exp: x.exp,
            kind: x.kind,
            coeff,
        })
    }
}
/// Dispatch decimal256 through full-width intermediates.
#[derive(Clone, Copy)]
pub(super) struct Format256;
/// Common exponent limits for both decimal256 encodings.
pub(super) const SPEC: Format = Format {
    bits: 256,
    exponent_bits: 22,
    p: 70,
    emax: 1_572_864,
};
/// A quiet invalid result, without an implementation-specific diagnostic.
const INVALID: (Fields, Status) = (
    Fields::special(false, Kind::Quiet),
    Status::INVALID_OPERATION,
);

super::arithmetic::product_ops!(Fields, Format256);

impl Format256 {
    /// Retain all 140 digits of each product through cancellation.
    const fn product_sum(self, a: Fields, b: Fields, c: Fields, d: Fields, floor: bool) -> Value {
        crate::fixed::fused_sum(a.product(b), c.product(d), floor)
    }

    /// Round only after the exact pair has been combined.
    const fn round_products(
        self,
        a: Fields,
        b: Fields,
        c: Fields,
        d: Fields,
        r: Rounding,
    ) -> (Fields, Status) {
        self.round(
            self.product_sum(a, b, c, d, matches!(r, Rounding::Floor)),
            r,
        )
    }
}

impl Format256 {
    /// Align exact operands in the shared guarded sum.
    #[inline]
    pub(super) fn add(self, a: Fields, mut b: Fields, sub: bool, r: Rounding) -> (Fields, Status) {
        if a.kind != Kind::Finite || b.kind != Kind::Finite {
            if let Some(z) = nan(&[a, b]) {
                return z;
            }
            b.neg ^= sub;
            return if a.kind == b.kind && a.neg != b.neg {
                INVALID
            } else if a.kind == Kind::Infinite {
                (a, Status::EMPTY)
            } else {
                (b, Status::EMPTY)
            };
        }
        b.neg ^= sub;
        let floor = r == Rounding::Floor;
        self.round(a.wide().sum(b.wide(), floor), r)
    }
    /// Keep all 140 product digits until after cancellation.
    pub(super) fn product(
        self,
        a: Fields,
        b: Fields,
        c: Option<Fields>,
        r: Rounding,
    ) -> (Fields, Status) {
        let inf = a.kind == Kind::Infinite || b.kind == Kind::Infinite;
        if inf
            && ((a.kind == Kind::Finite && a.coeff.is_zero())
                || (b.kind == Kind::Finite && b.coeff.is_zero()))
        {
            return INVALID;
        }
        if let Some(z) = nan(&[a, b, c.unwrap_or(a)]) {
            return z;
        }
        if inf {
            let neg = a.neg ^ b.neg;
            if c.is_some_and(|c| c.kind == Kind::Infinite && c.neg != neg) {
                return INVALID;
            }
            return (Fields::special(neg, Kind::Infinite), Status::EMPTY);
        }
        if let Some(c) = c
            && c.kind == Kind::Infinite
        {
            return (c, Status::EMPTY);
        }
        let p = a.product(b);
        self.round(
            if let Some(z) = c {
                crate::fixed::fused_sum(p, z.wide(), r == Rounding::Floor)
            } else {
                p
            },
            r,
        )
    }
    /// Divide with the preferred exponent of an exact quotient.
    #[inline]
    pub(super) fn divide(self, a: Fields, b: Fields, r: Rounding) -> (Fields, Status) {
        if (a.kind != Kind::Finite || b.kind != Kind::Finite)
            && let Some(z) = nan(&[a, b])
        {
            return z;
        }
        let neg = a.neg ^ b.neg;
        if a.kind == Kind::Infinite {
            if b.kind == Kind::Infinite {
                return INVALID;
            }
            return (Fields::special(neg, Kind::Infinite), Status::EMPTY);
        }
        if b.kind == Kind::Infinite {
            return (Fields::finite(neg, 0, self.etiny()), Status::CLAMPED);
        }
        if b.coeff.is_zero() {
            if a.coeff.is_zero() {
                return (INVALID.0, INVALID.1 | Status::DIVISION_UNDEFINED);
            }
            return (
                Fields::special(neg, Kind::Infinite),
                Status::DIVISION_BY_ZERO,
            );
        }
        if a.coeff.is_zero() {
            return self.round(Value::new(neg, Wide::ZERO, a.exp - b.exp), r);
        }
        self.round(Value::long_quotient(a.wide(), b.wide(), 70), r)
    }
    /// Reject quotients exceeding precision before aligning the dividend.
    pub(super) fn remainder(self, a: Fields, b: Fields, r: Rounding) -> (Fields, Status) {
        if let Some(z) = nan(&[a, b]) {
            return z;
        }
        if a.kind == Kind::Infinite {
            return INVALID;
        }
        if b.kind == Kind::Infinite {
            return self.round(a.wide(), r);
        }
        if b.coeff.is_zero() {
            return if a.coeff.is_zero() {
                (INVALID.0, INVALID.1 | Status::DIVISION_UNDEFINED)
            } else {
                INVALID
            };
        }
        let e = a.exp.min(b.exp);
        if a.coeff.is_zero() {
            return (Fields::finite(a.neg, 0, e), Status::EMPTY);
        }
        let delta = a.wide().adjusted() - b.wide().adjusted();
        if delta > SPEC.p as i64 {
            return (INVALID.0, INVALID.1 | Status::DIVISION_IMPOSSIBLE);
        }
        if delta < 0 {
            return self.round(a.wide().sum(Fields::finite(a.neg, 0, e).wide(), false), r);
        }
        let (q, m) = (Wide::from(a.coeff) * ten((a.exp - e) as usize))
            .div_rem(Wide::from(b.coeff) * ten((b.exp - e) as usize));
        if q >= ten(SPEC.p) {
            return (INVALID.0, INVALID.1 | Status::DIVISION_IMPOSSIBLE);
        }
        self.round(Value::new(a.neg, m, e), r)
    }
    /// Integer square root with an explicit guard digit and remainder.
    pub(super) const fn sqrt(self, x: Fields, r: Rounding) -> (Fields, Status) {
        if let Some(z) = nan(&[x]) {
            return z;
        }
        if x.neg && (matches!(x.kind, Kind::Infinite) || x.coeff.bit_len() != 0) {
            return INVALID;
        }
        if matches!(x.kind, Kind::Infinite) {
            return (x, Status::EMPTY);
        }
        self.round(x.wide().sqrt(70), r)
    }
    /// Force the requested quantum and detect coefficient overflow.
    pub(super) fn quantize(self, x: Fields, scale: i64, r: Rounding) -> (Fields, Status) {
        if let Some(z) = nan(&[x]) {
            return z;
        }
        let e = scale.saturating_neg();
        if x.kind == Kind::Infinite || e < self.etiny() || e > SPEC.emax {
            return INVALID;
        }
        if x.coeff.is_zero() {
            return self.round(Value::new(x.neg, Wide::ZERO, e), r);
        }
        if x.wide().adjusted() - e >= SPEC.p as i64 {
            return INVALID;
        }
        let (v, lost) = if e <= x.exp {
            (
                Value::new(x.neg, x.wide().m * ten((x.exp - e) as usize), e),
                false,
            )
        } else {
            let (q, lost) = rounded_cut(x.wide(), e - x.exp, r);
            (Value::new(x.neg, q, e), lost)
        };
        if v.m >= ten(SPEC.p) || (!v.m.is_zero() && v.adjusted() > SPEC.emax) {
            return INVALID;
        }
        let (z, mut flags) = self.round(v, r);
        if e > x.exp {
            flags |= Status::ROUNDED;
        }
        if lost {
            flags |= Status::INEXACT;
        }
        (z, flags)
    }

    /// At a power of ten the predecessor can have an extra fractional place.
    pub(super) fn next(self, x: Fields, down: bool) -> Fields {
        if x.kind >= Kind::Quiet {
            return Fields {
                kind: Kind::Quiet,
                ..x
            };
        }
        let limit = ten(70);
        if x.kind == Kind::Infinite {
            return if x.neg == down {
                x
            } else {
                Fields::new(x.neg, U::from(limit - Wide::ONE), self.etop())
            };
        }
        if x.coeff.is_zero() {
            return Fields::finite(down, 1, self.etiny());
        }
        let shift = (70 - digits(x.wide().m)).min(x.exp - self.etiny());
        let mut e = x.exp - shift;
        let mut m = x.wide().m * ten(shift as usize);
        if x.neg == down {
            m = m.wrapping_add(Wide::ONE);
            if m == limit {
                if e == self.etop() {
                    return Fields::special(x.neg, Kind::Infinite);
                }
                m /= Wide::from(10);
                e += 1;
            }
        } else if m == ten(69) && e > self.etiny() {
            m = limit - Wide::ONE;
            e -= 1;
        } else {
            m -= Wide::ONE;
        }
        Fields::new(x.neg, U::from(m), e)
    }

    /// Equal numbers retain the source quantum and take the target sign.
    pub(super) fn toward(self, x: Fields, y: Fields) -> Fields {
        if let Some((z, _)) = nan(&[x, y]) {
            return z;
        }
        match x.compare(y) {
            Some(Ordering::Equal) => Fields { neg: y.neg, ..x },
            order => self.next(x, order == Some(Ordering::Greater)),
        }
    }
}
impl Fields {
    /// Widen before multiplying. Both coefficients fit in 233 bits.
    pub(super) const fn product(self, b: Self) -> Value {
        Value::new(
            self.neg ^ b.neg,
            product_256(self.wide().m, b.wide().m),
            self.exp + b.exp,
        )
    }
}
/// Discard low digits once, preserving the midpoint and sticky tail.
const fn rounded_cut(v: Value, cut: i64, r: Rounding) -> (Wide, bool) {
    let (mut m, lost, half) = v.cut(cut);
    if lost && r.increment(v.neg, last_digit(m), half) {
        m = m.wrapping_add(Wide::ONE)
    }
    (m, lost)
}
impl Format256 {
    /// Lowest stored exponent.
    pub(super) const fn etiny(self) -> i64 {
        SPEC.etiny()
    }
    /// Highest stored exponent.
    const fn etop(self) -> i64 {
        SPEC.etop()
    }
    /// Apply precision and gradual underflow in one cut. Test overflow
    /// before expanding a short coefficient to the highest stored quantum.
    pub(super) const fn round(self, v: Value, r: Rounding) -> (Fields, Status) {
        use super::rounding::conditions;
        let (low, top) = (self.etiny(), self.etop());
        if v.exact_zero() {
            let e = if v.e < low {
                low
            } else if v.e > top {
                top
            } else {
                v.e
            };
            return (
                Fields::finite(v.neg, 0, e),
                conditions(e != v.e, false, false, false, false),
            );
        }
        let adj = v.adjusted();
        let tiny = adj < 1 - SPEC.emax;
        let lower = if v.e < low { low } else { v.e };
        let mut e = if lower < adj - 69 { adj - 69 } else { lower };
        let cut = e - v.e;
        let (mut m, lost) = rounded_cut(v, cut, r);
        if m.const_eq(&POWERS[70]) {
            m = POWERS[69];
            e += 1;
        }
        let clamped = m.bit_len() == 0 || e > top;
        if e > top {
            if e + digits(m) - 1 > SPEC.emax {
                let z = if r.increment(v.neg, 9, Ordering::Greater) {
                    Fields::special(v.neg, Kind::Infinite)
                } else {
                    Fields::new(v.neg, Fields::MAX, top)
                };
                return (z, conditions(false, cut > 0, lost, tiny, true));
            }
            m = scale_256(m, (e - top) as u32);
            e = top;
        }
        (
            Fields::new(
                v.neg,
                {
                    let [a, b, c, d, ..] = m.into_limbs();
                    U::from_limbs([a, b, c, d])
                },
                e,
            ),
            conditions(clamped, cut > 0, lost, tiny, false),
        )
    }
}
