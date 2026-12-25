//! Decimal256 uses 23 declets or a 233-bit binary coefficient.
//! Keep the wider carrier out of the native arithmetic fast paths.

use core::{cmp::Ordering, fmt};

use Bits256 as U;
/// Raw 256-bit interchange word. Limb zero is least significant.
pub use ruint::aliases::U256 as Bits256;

use super::{
    Decoded, Format,
    encoding::{declets, pack},
    kernel::{field, place, place_groups},
};
use crate::{
    ConversionError, Kind, Rounding, Status,
    bounded::{POWERS, Value, Wide, digits, greater, product_256, scale_256, ten},
    limbs::{pair, scale, split_half},
};

/// Stored exponent bias, including gradual underflow.
const BIAS: i64 = 1_572_932;
/// High limb bit offset of the exponent continuation.
const SHIFT: u32 = 38;
/// Mask covering the tail in the most significant limb.
const TAIL: u64 = (1 << SHIFT) - 1;

/// Largest coefficient with a given leading digit and 23 groups of nines.
pub(super) const fn maximum(lead: u64) -> U {
    let mut a = [lead, 0, 0, 0];
    let mut i = 0;
    while i < 23 {
        a = scale(a, 1000, 999).0;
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
    pub(crate) const fn finite(neg: bool, n: u128, exp: i64) -> Self {
        Self::new(neg, U::from_limbs([n as u64, (n >> 64) as u64, 0, 0]), exp)
    }
    /// Construct an already bounded finite number.
    pub(crate) const fn new(neg: bool, coeff: U, exp: i64) -> Self {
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
            // Five declets follow the leading digit, then three full groups.
            let bits = bits.as_limbs();
            let mut a = [declets(first, field(bits, 180), 50), 0, 0, 0];
            let mut i = 3;
            while i > 0 {
                i -= 1;
                let low = declets(0, field(bits, i * 60), 60);
                a = scale(a, 1_000_000_000_000_000_000, low).0;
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
        let (q, low) = split_half(self.coeff.into_limbs());
        let mut bits = [0; 4];
        let (msd, first) = pack(place_groups(&mut bits, pair(q), low), 50);
        place(&mut bits, 180, first);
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
        let bits = U::from_limbs(bits);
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
    pub(crate) const fn compact(self) -> Option<Decoded> {
        let [a, b, c, d] = self.coeff.into_limbs();
        if c | d != 0 {
            return None;
        }
        Some(Decoded {
            neg: self.neg,
            kind: self.kind,
            exp: self.exp,
            coeff: a as u128 | ((b as u128) << 64),
        })
    }
    /// Already in the workspace representation.
    pub(super) const fn math_word(self) -> Self {
        self
    }
    /// Number of digits of the significand or payload.
    pub(crate) const fn precision(self) -> usize {
        digits(self.wide().m) as usize
    }
    /// Test integrality without expanding positive exponents.
    pub(crate) const fn integer(self) -> bool {
        matches!(self.kind, Kind::Finite) && (self.exp >= 0 || !self.wide().cut(-self.exp).1)
    }
    /// Reject nonfinite and fractional operands during primitive conversion.
    pub(crate) const fn integer_magnitude(self) -> Result<u128, ConversionError> {
        if !matches!(self.kind, Kind::Finite) {
            return Err(ConversionError::NonFinite);
        }
        self.wide().scaled(0, None)
    }
    /// Align only when the leading positions agree.
    pub(super) const fn magnitude(self, b: Self) -> Ordering {
        match (self.kind, b.kind) {
            (Kind::Infinite, Kind::Infinite) => Ordering::Equal,
            (Kind::Infinite, _) => Ordering::Greater,
            (_, Kind::Infinite) => Ordering::Less,
            _ => crate::traits::order::magnitude(self.wide(), b.wide()),
        }
    }
    /// Orders all representations, including signed zeros and NaN diagnostics.
    pub(crate) const fn total_cmp(self, b: Self) -> Ordering {
        crate::traits::order::compare(self.wide(), self.kind, b.wide(), b.kind, true)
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
        x.math_word()
    }
}
impl Decoded {
    /// Widen a compact operand without re-encoding it.
    pub(super) const fn math_word(self) -> Fields {
        Fields {
            kind: self.kind,
            ..Fields::finite(self.neg, self.coeff, self.exp)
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
    /// Keep all 140 digits before cancellation.
    const fn round_product(
        self,
        a: Fields,
        b: Fields,
        c: Option<Fields>,
        r: Rounding,
    ) -> (Fields, Status) {
        let p = a.product(b);
        self.round(
            if let Some(z) = c {
                crate::fixed::fused_sum(p, z.wide(), matches!(r, Rounding::Floor))
            } else {
                p
            },
            r,
        )
    }
    /// Handle exceptional operands before selecting the divider.
    const fn division_special(self, a: Fields, b: Fields, r: Rounding) -> Option<(Fields, Status)> {
        if let Some(z) = nan(&[a, b]) {
            return Some(z);
        }
        let neg = a.neg ^ b.neg;
        if matches!(a.kind, Kind::Infinite) {
            return Some(if matches!(b.kind, Kind::Infinite) {
                INVALID
            } else {
                (Fields::special(neg, Kind::Infinite), Status::EMPTY)
            });
        }
        if matches!(b.kind, Kind::Infinite) {
            return Some((Fields::finite(neg, 0, self.etiny()), Status::CLAMPED));
        }
        if b.coeff.bit_len() == 0 {
            return Some(if a.coeff.bit_len() == 0 {
                (
                    INVALID.0,
                    Status(INVALID.1.0 | Status::DIVISION_UNDEFINED.0),
                )
            } else {
                (
                    Fields::special(neg, Kind::Infinite),
                    Status::DIVISION_BY_ZERO,
                )
            });
        }
        if a.coeff.bit_len() == 0 {
            return Some(self.round(Value::new(neg, Wide::ZERO, a.exp - b.exp), r));
        }
        None
    }
    /// Keep only a bounded remainder in constant expressions.
    pub(super) const fn const_divide(self, a: Fields, b: Fields, r: Rounding) -> (Fields, Status) {
        if let Some(z) = self.division_special(a, b, r) {
            return z;
        }
        self.round(Value::guarded_quotient(a.wide(), b.wide(), 70), r)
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
    pub(super) const fn quantize(self, x: Fields, scale: i64, r: Rounding) -> (Fields, Status) {
        if let Some(z) = nan(&[x]) {
            return z;
        }
        let e = scale.saturating_neg();
        if matches!(x.kind, Kind::Infinite) || e < self.etiny() || e > SPEC.emax {
            return INVALID;
        }
        if x.coeff.bit_len() == 0 {
            return self.round(Value::new(x.neg, Wide::ZERO, e), r);
        }
        if x.wide().adjusted() - e >= SPEC.p as i64 {
            return INVALID;
        }
        let (v, lost) = if e <= x.exp {
            (
                Value::new(x.neg, scale_256(x.wide().m, (x.exp - e) as u32), e),
                false,
            )
        } else {
            let (q, lost) = crate::traits::round::rounded_cut(x.wide(), e - x.exp, r);
            (Value::new(x.neg, q, e), lost)
        };
        if digits(v.m) > SPEC.p as i64 || (v.m.bit_len() != 0 && v.adjusted() > SPEC.emax) {
            return INVALID;
        }
        let (z, mut flags) = self.round(v, r);
        if e > x.exp {
            flags.0 |= Status::ROUNDED.0;
        }
        if lost {
            flags.0 |= Status::INEXACT.0;
        }
        (z, flags)
    }

    /// At a power of ten the predecessor can have an extra fractional place.
    pub(super) const fn next(self, x: Fields, down: bool) -> Fields {
        if matches!(x.kind, Kind::Quiet | Kind::Signaling) {
            return Fields {
                kind: Kind::Quiet,
                ..x
            };
        }
        let limit = POWERS[70];
        if matches!(x.kind, Kind::Infinite) {
            return if x.neg == down {
                x
            } else {
                Fields::new(x.neg, Fields::MAX, self.etop())
            };
        }
        if x.coeff.bit_len() == 0 {
            return Fields::finite(down, 1, self.etiny());
        }
        let room = 70 - digits(x.wide().m);
        let available = x.exp - self.etiny();
        let shift = if room < available { room } else { available };
        let mut e = x.exp - shift;
        let mut m = scale_256(x.wide().m, shift as u32);
        if x.neg == down {
            m = m.wrapping_add(Wide::ONE);
            if m.const_eq(&limit) {
                if e == self.etop() {
                    return Fields::special(x.neg, Kind::Infinite);
                }
                m = POWERS[69];
                e += 1;
            }
        } else if m.const_eq(&POWERS[69]) && e > self.etiny() {
            m = limit.wrapping_sub(Wide::ONE);
            e -= 1;
        } else {
            m = m.wrapping_sub(Wide::ONE);
        }
        let [a, b, c, d, ..] = m.into_limbs();
        Fields::new(x.neg, U::from_limbs([a, b, c, d]), e)
    }

    /// Equal numbers retain the source quantum and take the target sign.
    pub(super) const fn toward(self, x: Fields, y: Fields) -> Fields {
        if let Some((z, _)) = nan(&[x, y]) {
            return z;
        }
        match crate::traits::order::compare(x.wide(), x.kind, y.wide(), y.kind, false) {
            Ordering::Equal => Fields { neg: y.neg, ..x },
            order => self.next(x, matches!(order, Ordering::Greater)),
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
impl Format256 {
    /// Lowest stored exponent.
    pub(super) const fn etiny(self) -> i64 {
        SPEC.etiny()
    }
    /// Highest stored exponent.
    const fn etop(self) -> i64 {
        SPEC.etop()
    }
    /// Round an exact input of at most 38 digits, which only the
    /// exponent limits can change.
    pub(super) const fn scanned(self, neg: bool, m: u128, e: i64, r: Rounding) -> (Fields, Status) {
        if e >= 1 - SPEC.emax && e <= self.etop() {
            return (Fields::finite(neg, m, e), Status::EMPTY);
        }
        self.round(Value::new(neg, crate::traits::integer::extend(m), e), r)
    }
    /// Round a number of any length.
    pub(super) const fn round_value(self, v: Value, r: Rounding) -> (Fields, Status) {
        let range = (self.etiny(), self.etop());
        match super::narrow::rounded_value(&v, 70, range, r) {
            Some((m, e, flags)) => (Fields::new(v.neg, U::from_limbs(m), e), flags),
            None => self.round(v, r),
        }
    }
    /// Apply precision and gradual underflow in one cut. Test overflow
    /// before expanding a short coefficient to the highest stored quantum.
    pub(super) const fn round(self, v: Value, r: Rounding) -> (Fields, Status) {
        use super::rounding::conditions;
        let (low, top) = (self.etiny(), self.etop());
        if !v.tail && v.e >= 1 - SPEC.emax && v.e <= top && greater(POWERS[70], v.m) {
            // The coefficient fits, and nothing is subnormal or clamped.
            let [a, b, c, d, ..] = v.m.into_limbs();
            let z = Fields::new(v.neg, U::from_limbs([a, b, c, d]), v.e);
            return (z, Status::EMPTY);
        }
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
        let (mut m, lost) = crate::traits::round::rounded_cut(v, cut, r);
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

#[cfg(test)]
mod tests {
    use core::cmp::Ordering;

    use super::{Fields, Kind, U};
    use crate::{
        Dpd256, Rounding,
        dpd::{DECODE, ENCODE},
    };

    /// Check each declet, then every encoder and decoder of the format.
    #[test]
    fn dpd_groups_match_ruint() {
        let mut values = std::vec![U::ZERO, Fields::MAX];
        for k in 0..70 {
            let ten = U::from(10).pow(U::from(k));
            values.extend([ten - U::ONE, ten, ten + U::ONE, Fields::MAX / ten]);
            values.push(Fields::MAX / U::from(7) / ten);
        }
        for m in values {
            for kind in [Kind::Finite, Kind::Quiet] {
                let (mut rest, lead) = (m, m / U::from(10).pow(U::from(69)));
                if kind != Kind::Finite && !lead.is_zero() {
                    continue;
                }
                let x = Fields {
                    kind,
                    ..Fields::new(true, m, 0)
                };
                let bits = x.encode(true);
                for i in 0..23 {
                    let group = (rest % U::from(1000)).to::<usize>();
                    let declet: U = (bits >> (10 * i)) & U::from(1023);
                    assert_eq!(declet, U::from(*ENCODE.get(group).unwrap()), "{m} {i}");
                    let back = *DECODE.get(declet.to::<usize>()).unwrap();
                    assert_eq!(usize::from(back), group);
                    rest /= U::from(1000);
                }
                assert_eq!(rest, lead, "{m}");
                let y = Fields::decode(bits, true);
                assert_eq!((y.neg, y.kind, y.coeff), (true, kind, m));
                if kind != Kind::Finite {
                    continue;
                }
                assert_eq!(y.exp, 0);
                // Multiplication by one uses the encoder of the kernel.
                let x = Dpd256::from_le_bytes(bits.to_le_bytes());
                let one = "1".parse::<Dpd256>().unwrap();
                let (z, flags) = x.mul_round(one, Rounding::HalfEven);
                assert!(flags.is_empty());
                assert_eq!(U::from_le_bytes(z.to_le_bytes()), bits, "{m}");
                assert_eq!(x.total_cmp(&z), Ordering::Equal);
            }
        }
    }
}
