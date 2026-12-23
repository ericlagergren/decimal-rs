//! IEEE decimal interchange. The native storage here is BID.
//! DPD transcodes via two constant declet tables.
use crate::{Context, Decimal as D, Kind, ParseError, Rounding, Small, Status};
use core::{cmp::Ordering, fmt, ops, str::FromStr};

const fn declet(n: u16) -> u16 {
    let (a, b, c) = (n / 100, n / 10 % 10, n % 10);
    let (x, y, z) = (a & 6, b & 6, c & 6);
    let flags = (a & 1) << 7 | (b & 1) << 4 | c & 1;
    // Each low bit is invariant. The locations of the high digit bits
    // depend only on which digits are 8 or 9.
    flags
        | match (a >= 8, b >= 8, c >= 8) {
            (false, false, false) => x << 7 | y << 4 | z,
            (false, false, true) => x << 7 | y << 4 | 8,
            (false, true, false) => x << 7 | z << 4 | 10,
            (false, true, true) => x << 7 | 78,
            (true, false, false) => z << 7 | y << 4 | 12,
            (true, false, true) => y << 7 | 46,
            (true, true, false) => z << 7 | 14,
            (true, true, true) => 110,
        }
}
const ENCODE: [u16; 1000] = {
    let mut t = [0; 1000];
    let mut n = 0;
    while n < 1000 {
        t[n] = declet(n as u16);
        n += 1
    }
    t
};
const DECODE: [u16; 1024] = {
    let mut t = [0; 1024];
    let mut n = 0;
    while n < 1000 {
        let v = ENCODE[n] as usize;
        t[v] = n as u16;
        if v & 110 == 110 {
            t[v | 256] = n as u16;
            t[v | 512] = n as u16;
            t[v | 768] = n as u16
        }
        n += 1
    }
    t
};
#[derive(Clone, Copy)]
struct Format {
    bits: u32,
    eb: u32,
    ctx: Context,
}
const fn mask(n: u32) -> u128 {
    (1u128 << n) - 1
}
impl Format {
    fn encode(self, x: &D, dpd: bool) -> u128 {
        let s = self.bits - 1;
        let sign = u128::from(x.neg) << s;
        if x.is_infinite() {
            return sign | 30 << (s - 5);
        }
        let mut m = match x.coeff {
            Small(n) => n,
            _ => unreachable!("rounded interchange coefficient fits u128"),
        };
        let nan = x.is_nan();
        let mut tail = 0;
        let k = s - 5 - (self.eb - 2);
        if dpd {
            for shift in (0..k).step_by(10) {
                tail |= u128::from(ENCODE[(m % 1000) as usize]) << shift;
                m /= 1000
            }
        }
        if nan {
            return sign | 31 << (s - 5) | u128::from(x.is_signaling()) << (s - 6) | tail | m;
        }
        let e = (x.exp - self.ctx.etiny()) as u128;
        if dpd {
            let high = e >> (self.eb - 2);
            let comb = if m >= 8 {
                24 | (high << 1) | (m & 1)
            } else {
                high << 3 | m
            };
            return sign | comb << (s - 5) | (e & mask(self.eb - 2)) << k | tail;
        }
        let w = s - self.eb;
        if m <= mask(w) {
            sign | e << w | m
        } else {
            sign | 3 << (s - 2) | e << (w - 2) | (m & mask(w - 2))
        }
    }
    fn decode(self, bits: u128, dpd: bool) -> D {
        let s = self.bits - 1;
        let neg = bits >> s != 0;
        let comb = (bits >> (s - 5)) & 31;
        if comb == 30 {
            return D::INFINITY.with_sign(neg);
        }
        let nan = comb == 31;
        let k = s - 5 - (self.eb - 2);
        let mut m;
        let e;
        if dpd {
            let high = if comb >= 24 {
                (comb >> 1) & 3
            } else {
                comb >> 3
            };
            e = high << (self.eb - 2) | (bits >> k) & mask(self.eb - 2);
            m = if nan {
                0
            } else if comb >= 24 {
                8 | (comb & 1)
            } else {
                comb & 7
            };
            for i in (0..k / 10).rev() {
                m = m * 1000 + u128::from(DECODE[((bits >> (i * 10)) & 1023) as usize])
            }
        } else {
            let w = s - self.eb;
            if nan {
                e = 0;
                m = bits & mask(k)
            } else if comb >= 24 {
                e = bits >> (w - 2) & mask(self.eb);
                m = 1 << w | (bits & mask(w - 2))
            } else {
                e = bits >> w & mask(self.eb);
                m = bits & mask(w)
            }
            if m >= 10u128.pow(self.ctx.p as u32 - u32::from(nan)) {
                m = 0
            }
        }
        if nan {
            return D {
                neg,
                kind: if bits & (1 << (s - 6)) != 0 {
                    Kind::Signaling
                } else {
                    Kind::Quiet
                },
                exp: 0,
                coeff: Small(m),
            };
        }
        D::raw(neg, Small(m), e as i64 + self.ctx.etiny())
    }
}
macro_rules! interchange {
    ($name:ident, $storage:ty, $eb:literal, $ctx:ident) => {
        #[doc=concat!("IEEE ",stringify!($name)," interchange value. Stored as binary integer decimal (BID).")]
        #[repr(transparent)]
        #[derive(Clone, Copy, Debug)]
        #[must_use]
        pub struct $name($storage);
        impl $name {
            const FORMAT: Format = Format {
                bits: <$storage>::BITS,
                eb: $eb,
                ctx: Context::$ctx,
            };
            /// Number of decimal digits retained.
            pub const DIGITS: usize = Context::$ctx.precision();
            /// Positive zero with quantum one.
            pub const ZERO: Self = Self(
                ((-Context::$ctx.etiny()) as $storage)
                    << (<$storage>::BITS - 1 - $eb),
            );
            /// Positive one.
            pub const ONE: Self = Self(Self::ZERO.0 | 1);
            /// Positive infinity.
            pub const INFINITY: Self = Self(30 << (<$storage>::BITS - 6));
            /// Negative infinity.
            pub const NEG_INFINITY: Self = Self(Self::INFINITY.0 | (1 << (<$storage>::BITS - 1)));
            /// Quiet NaN.
            pub const NAN: Self = Self(31 << (<$storage>::BITS - 6));
            /// Signaling NaN.
            pub const SNAN: Self = Self(63 << (<$storage>::BITS - 7));
            /// Smallest positive subnormal.
            pub const MIN_POSITIVE_SUBNORMAL: Self = Self(1);
            /// Whether the sign bit is set.
            pub const fn is_sign_negative(self) -> bool {
                self.0 >> (<$storage>::BITS - 1) != 0
            }
            /// Whether the value is finite.
            pub const fn is_finite(self) -> bool {
                (self.0 >> (<$storage>::BITS - 6)) & 31 < 30
            }
            /// Whether the value is a NaN.
            pub const fn is_nan(self) -> bool {
                (self.0 >> (<$storage>::BITS - 6)) & 31 == 31
            }
            /// Whether the value is infinite.
            pub const fn is_infinite(self) -> bool {
                (self.0 >> (<$storage>::BITS - 6)) & 31 == 30
            }
            /// Signless magnitude with the same trailing bits.
            pub const fn abs(self) -> Self {
                Self(self.0 & (<$storage>::MAX >> 1))
            }
            /// Compares representations using the decimal total order.
            pub fn total_cmp(&self, b: &Self) -> Ordering {
                self.to_decimal().total_cmp(&b.to_decimal())
            }
            /// Fused multiply-add, rounded once to nearest with ties to even.
            pub fn mul_add(self, b: Self, d: Self) -> Self {
                self.mul_add_round(b, d, Rounding::HalfEven).0
            }
            /// Constructs from raw BID bits, preserving noncanonical encodings.
            pub const fn from_bits(bits: $storage) -> Self {
                Self(bits)
            }
            /// Raw BID interchange bits.
            pub const fn to_bits(self) -> $storage {
                self.0
            }
            /// Decodes densely packed decimal interchange bits.
            pub fn from_dpd_bits(bits: $storage) -> Self {
                Self::pack(&Self::FORMAT.decode(bits as u128, true))
            }
            /// Canonical densely packed decimal encoding.
            pub fn to_dpd_bits(self) -> $storage {
                Self::FORMAT.encode(&self.to_decimal(), true) as $storage
            }
            /// Lossless conversion to arbitrary precision, canonicalizing redundant encodings.
            pub fn to_decimal(self) -> D {
                Self::FORMAT.decode(self.0 as u128, false)
            }
            fn pack(x: &D) -> Self {
                Self(Self::FORMAT.encode(x, false) as $storage)
            }
            /// Converts with a rounding direction and returns raised conditions.
            pub fn round_from(x: &D, mode: Rounding) -> (Self, Status) {
                let mut c = Context::$ctx.with_rounding(mode);
                let mut z = c.round(x);
                if x.is_signaling() {
                    z.kind = Kind::Signaling;
                    c.clear_status();
                }
                (Self::pack(&z), c.status())
            }
            /// Adds with explicit rounding and flags.
            pub fn add_round(self, b: Self, r: Rounding) -> (Self, Status) {
                self.eval(b, r, Context::add)
            }
            /// Subtracts with explicit rounding and flags.
            pub fn sub_round(self, b: Self, r: Rounding) -> (Self, Status) {
                self.eval(b, r, Context::sub)
            }
            /// Multiplies with explicit rounding and flags.
            pub fn mul_round(self, b: Self, r: Rounding) -> (Self, Status) {
                self.eval(b, r, Context::mul)
            }
            /// Divides with explicit rounding and flags.
            pub fn div_round(self, b: Self, r: Rounding) -> (Self, Status) {
                self.eval(b, r, Context::div)
            }
            fn eval(self, b: Self, r: Rounding, op: fn(&mut Context, &D, &D) -> D) -> (Self, Status) {
                let mut c = Context::$ctx.with_rounding(r);
                let z = op(&mut c, &self.to_decimal(), &b.to_decimal());
                (Self::pack(&z), c.status())
            }
            /// Fused multiply-add with explicit rounding and flags.
            pub fn mul_add_round(self, b: Self, d: Self, r: Rounding) -> (Self, Status) {
                let mut c = Context::$ctx.with_rounding(r);
                let z = c.fma(&self.to_decimal(), &b.to_decimal(), &d.to_decimal());
                (Self::pack(&z), c.status())
            }
            /// Square root rounded to nearest, ties to even.
            pub fn sqrt(self) -> Self {
                let mut c = Context::$ctx;
                Self::pack(&c.sqrt(&self.to_decimal()))
            }
        }
        impl TryFrom<&D> for $name {
            type Error = crate::ConversionError;
            fn try_from(x: &D) -> Result<Self, Self::Error> {
                let (z, flags) = Self::round_from(x, Rounding::HalfEven);
                if flags.contains(Status::OVERFLOW) {
                    return Err(crate::ConversionError::Range);
                }
                if flags.contains(Status::INEXACT) || x.is_nan() && x.precision() >= Self::DIGITS {
                    return Err(crate::ConversionError::Inexact);
                }
                Ok(z)
            }
        }
        impl From<$name> for D {
            fn from(x: $name) -> Self {
                x.to_decimal()
            }
        }
        impl Default for $name {
            fn default() -> Self {
                Self::ZERO
            }
        }
        impl FromStr for $name {
            type Err = ParseError;
            fn from_str(s: &str) -> Result<Self, ParseError> {
                let x = s.parse::<D>()?;
                if x.is_nan() && x.precision() >= Self::FORMAT.ctx.p {
                    return Err(ParseError);
                }
                Ok(Self::round_from(&x, Rounding::HalfEven).0)
            }
        }
        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.to_decimal().fmt(f)
            }
        }
        impl PartialEq for $name {
            fn eq(&self, b: &Self) -> bool {
                self.to_decimal() == b.to_decimal()
            }
        }
        impl PartialOrd for $name {
            fn partial_cmp(&self, b: &Self) -> Option<Ordering> {
                self.to_decimal().partial_cmp(&b.to_decimal())
            }
        }
        impl ops::Add for $name {
            type Output = Self;
            fn add(self, b: Self) -> Self {
                self.add_round(b, Rounding::HalfEven).0
            }
        }
        impl ops::Sub for $name {
            type Output = Self;
            fn sub(self, b: Self) -> Self {
                self.sub_round(b, Rounding::HalfEven).0
            }
        }
        impl ops::Mul for $name {
            type Output = Self;
            fn mul(self, b: Self) -> Self {
                self.mul_round(b, Rounding::HalfEven).0
            }
        }
        impl ops::Div for $name {
            type Output = Self;
            fn div(self, b: Self) -> Self {
                self.div_round(b, Rounding::HalfEven).0
            }
        }
        impl ops::Rem for $name {
            type Output = Self;
            fn rem(self, b: Self) -> Self {
                self.eval(b, Rounding::HalfEven, Context::rem).0
            }
        }
        impl ops::Neg for $name {
            type Output = Self;
            fn neg(self) -> Self {
                Self(self.0 ^ (1 << (<$storage>::BITS - 1)))
            }
        }
    };
}
interchange!(Decimal32, u32, 8, DECIMAL32);
interchange!(Decimal64, u64, 10, DECIMAL64);
interchange!(Decimal128, u128, 14, DECIMAL128);

/// Raw densely packed decimal interchange words. Sign operations preserve
/// all other bits, including redundant declets and reserved payload bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct Dpd<T>(pub T);
macro_rules! dpd {
    ($t:ty,$decimal:ident) => {
        impl Dpd<$t> {
            /// Changes only the sign bit.
            pub const fn with_sign(self, negative: bool) -> Self {
                let mask = 1 << (<$t>::BITS - 1);
                Self((self.0 & !mask) | if negative { mask } else { 0 })
            }
            /// Reads the raw sign bit.
            pub const fn is_sign_negative(self) -> bool {
                self.0 >> (<$t>::BITS - 1) != 0
            }
            /// Decodes to the corresponding IEEE value.
            pub fn decode(self) -> $decimal {
                $decimal::from_dpd_bits(self.0)
            }
        }
        impl ops::Neg for Dpd<$t> {
            type Output = Self;
            fn neg(self) -> Self {
                self.with_sign(!self.is_sign_negative())
            }
        }
    };
}
dpd!(u32, Decimal32);
dpd!(u64, Decimal64);
dpd!(u128, Decimal128);
