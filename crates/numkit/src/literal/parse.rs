//! Decimal text to a sign, coefficient and exponent.

use core::num::IntErrorKind;

use crate::{
    ConversionError, Kind, ParseError, Rounding,
    bounded::{Value, Wide},
    limbs,
};

/// Compare an ASCII keyword with a lowercase spelling on the minimum Rust version.
const fn keyword(s: &str, mut spelling: &[u8]) -> bool {
    let mut bytes = s.as_bytes();
    if bytes.len() != spelling.len() {
        return false;
    }
    while let ([x, rest @ ..], [y, tail @ ..]) = (bytes, spelling) {
        if x.to_ascii_lowercase() != *y {
            return false;
        }
        bytes = rest;
        spelling = tail;
    }
    true
}

/// Split off a sign and a possible special-value prefix. A failed
/// UTF-8 boundary check leaves the text for the digit scanner to reject.
pub(crate) const fn prefix(s: &str) -> (bool, Kind, &str) {
    let (neg, s) = match s.as_bytes() {
        [sign @ (b'-' | b'+'), ..] => (*sign == b'-', s.split_at(1).1),
        _ => (false, s),
    };
    if keyword(s, b"inf") || keyword(s, b"infinity") {
        return (neg, Kind::Infinite, "");
    }
    if let Some((tag, rest)) = s.split_at_checked(4)
        && keyword(tag, b"snan")
    {
        return (neg, Kind::Signaling, rest);
    }
    if let Some((tag, rest)) = s.split_at_checked(3)
        && keyword(tag, b"nan")
    {
        return (neg, Kind::Quiet, rest);
    }
    (neg, Kind::Finite, s)
}

/// Append at most 19 digits. The scanner keeps at most 78 significant
/// digits including the guard, so neither limb operation can overflow.
const fn append(m: Wide, word: u64, len: u32) -> Wide {
    let low = Wide::from_limbs([word, 0, 0, 0, 0, 0, 0, 0]);
    if m.bit_len() == 0 {
        low
    } else {
        crate::bounded::mul_digit(m, 10u64.pow(len)).wrapping_add(low)
    }
}

/// Exponents saturate here, far outside every format and context. Leave
/// room in an i64 to subtract the bounds of the widest context.
const EXPONENT_LIMIT: i64 = 4_000_000_000_000_000_000;

/// Read the digits after an exponent indicator. A valid integer of any
/// length saturates, so that rounding can overflow or underflow.
pub(crate) const fn exponent(s: &str) -> Result<i64, ParseError> {
    match i64::from_str_radix(s, 10) {
        Ok(e) if e > EXPONENT_LIMIT => Ok(EXPONENT_LIMIT),
        Ok(e) if e < -EXPONENT_LIMIT => Ok(-EXPONENT_LIMIT),
        Ok(e) => Ok(e),
        Err(e) => match e.kind() {
            IntErrorKind::PosOverflow => Ok(EXPONENT_LIMIT),
            IntErrorKind::NegOverflow => Ok(-EXPONENT_LIMIT),
            _ => Err(ParseError),
        },
    }
}

/// Value of eight ASCII digits, or None if any other byte is present.
#[inline]
const fn eight(bytes: [u8; 8]) -> Option<u64> {
    let v = u64::from_le_bytes(bytes);
    // Bit 7 is set by the sum above '9' and by the difference below '0'.
    // A carry or borrow only leaves a byte that is not a digit.
    if (v.wrapping_add(0x4646_4646_4646_4646) | v.wrapping_sub(0x3030_3030_3030_3030))
        & 0x8080_8080_8080_8080
        != 0
    {
        return None;
    }
    Some(join(v & 0x0f0f_0f0f_0f0f_0f0f))
}

/// Value of eight digits, the first in the low byte. Combine neighbors
/// into two, four and then eight digits.
#[inline]
const fn join(v: u64) -> u64 {
    let v = v.wrapping_mul(10 * 256 + 1) >> 8;
    let v = (v & 0x00ff_00ff_00ff_00ff).wrapping_mul(100 * 65_536 + 1) >> 16;
    (v & 0x0000_ffff_0000_ffff).wrapping_mul(10_000 * 4_294_967_296 + 1) >> 32
}

/// Repeat a byte in every lane.
const fn lanes(b: u8) -> u128 {
    u128::from_le_bytes([b; 16])
}

/// Load 1 to 16 bytes so that the last one occupies the top lane. Convert
/// each ASCII digit to its value and fill the unused low lanes with zeros.
/// Longer input would lose bytes.
#[inline]
pub(crate) const fn load(s: &[u8]) -> u128 {
    let up = 8 * (16 - s.len() as u32);
    // The two reads overlap on equal bytes, so OR joins them.
    let v = if let (Some(a), Some(b)) = (s.first_chunk::<8>(), s.last_chunk::<8>()) {
        (u64::from_le_bytes(*a) as u128) << up | (u64::from_le_bytes(*b) as u128) << 64
    } else if let (Some(a), Some(b)) = (s.first_chunk::<4>(), s.last_chunk::<4>()) {
        (u32::from_le_bytes(*a) as u128) << up | (u32::from_le_bytes(*b) as u128) << 96
    } else if let ([a, ..], [b, ..], [.., c]) = (s, s.split_at(s.len() / 2).1, s) {
        let middle = up + 8 * (s.len() as u32 / 2);
        (*a as u128) << up | (*b as u128) << middle | (*c as u128) << 120
    } else {
        return 0;
    };
    v ^ (lanes(b'0') >> up << up)
}

/// Bit offset of the first lane that held a byte before [`load`], or 128. A
/// borrow can only flag lanes above a real match, so the lowest is exact.
#[inline]
const fn lane(v: u128, byte: u8) -> u32 {
    let x = v ^ lanes(byte ^ b'0');
    let flags = x.wrapping_sub(lanes(1)) & !x & lanes(0x80);
    if flags == 0 {
        128
    } else {
        flags.trailing_zeros() - 7
    }
}

/// Delete the lane at a bit offset below 128. Move the lanes below it up
/// and shift in a zero.
#[inline]
const fn delete(v: u128, at: u32) -> u128 {
    let below = (1 << at) - 1;
    (v & below) << 8 | v & !(below << 8 | 0xff)
}

/// Value of 16 lanes, or None if one of them is above nine.
#[inline]
pub(crate) const fn sixteen(v: u128) -> Option<u64> {
    let high = lanes(0x80);
    if (((v & !high) + lanes(0x80 - 10)) | v) & high != 0 {
        return None;
    }
    Some(join(v as u64) * 100_000_000 + join((v >> 64) as u64))
}

/// Split off a leading sign without branching on it. Return whether it is
/// negative and the remaining bytes.
#[inline]
pub(crate) const fn sign(bytes: &[u8]) -> (bool, &[u8]) {
    let first = match bytes {
        [b, ..] => *b,
        [] => 0,
    };
    let signed = (first == b'-') | (first == b'+');
    (first == b'-', bytes.split_at(signed as usize).1)
}

/// The last bytes, at most 16.
#[inline]
const fn ending(bytes: &[u8]) -> &[u8] {
    bytes.split_at(bytes.len().saturating_sub(16)).1
}

/// Value and quantum of 1 to 32 bytes with digits and at most one point,
/// given the lanes of the [`ending`]. No branch depends on the position of
/// the point, and only the choice of the reads on the length.
#[inline]
const fn mantissa(bytes: &[u8], mut low: u128) -> Option<(u128, i64)> {
    let below = lane(low, b'.');
    if bytes.len() <= 16 {
        let mut e = 0;
        if below < 128 {
            // A lone point has no digits.
            if bytes.len() == 1 {
                return None;
            }
            low = delete(low, below);
            e = below as i64 / 8 - 15;
        }
        return match sixteen(low) {
            Some(m) => Some((m as u128, e)),
            None => None,
        };
    }
    let mut high = load(bytes.split_at(bytes.len() - 16).0);
    let at = lane(high, b'.');
    let mut e = 0;
    if at < 128 {
        high = delete(high, at);
        e = at as i64 / 8 - 31;
    } else if below < 128 {
        // The last digit of the high half moves into the lane it frees.
        low = delete(low, below) | high >> 120;
        high <<= 8;
        e = below as i64 / 8 - 15;
    }
    match (sixteen(high), sixteen(low)) {
        (Some(a), Some(b)) => Some((a as u128 * 10_000_000_000_000_000 + b as u128, e)),
        _ => None,
    }
}

/// Value and quantum of a [`mantissa`] with an optional exponent of one to
/// nine digits. Decline other text and longer numbers.
#[inline]
const fn lanes_of_digits(mut bytes: &[u8]) -> Option<(u128, i64)> {
    // The longest mantissa, a marker, a sign and nine digits.
    if bytes.is_empty() || bytes.len() > 43 {
        return None;
    }
    let mut last = load(ending(bytes));
    let mut exp = 0;
    // Digits and the point have bit 6 clear after the conversion. The marker
    // is among the last eleven bytes, and a test of one bit finds it.
    if last & lanes(0x40) != 0 {
        // Setting bit 5 folds both cases of the marker into one. Lanes below
        // the first byte are zero and never match.
        let at = lane(last | lanes(0x20), b'E');
        if at == 128 {
            return None;
        }
        let (digits, suffix) = bytes.split_at(bytes.len() + (at / 8) as usize - 16);
        let (down, suffix) = sign(suffix.split_at(1).1);
        if digits.is_empty() || suffix.is_empty() || suffix.len() > 9 {
            return None;
        }
        let Some(n) = sixteen(load(suffix)) else {
            return None;
        };
        exp = if down { -(n as i64) } else { n as i64 };
        bytes = digits;
        last = load(ending(bytes));
    }
    if bytes.len() > 32 {
        return None;
    }
    match mantissa(bytes, last) {
        Some((m, e)) => Some((m, e + exp)),
        None => None,
    }
}

/// The digits of a finite number in groups of 19.
struct Groups<const W: usize> {
    /// Sign of the number, including zero.
    neg: bool,
    /// The groups in use, the most significant first.
    words: [u64; W],
    /// Index of the last group in use.
    last: usize,
    /// Number of digits in the last group.
    len: u32,
    /// Exponent of the last digit.
    e: i64,
}

/// Read a finite number with at most 19 W digits, counting leading zeros,
/// and an exponent of at most nine digits. Leave everything else, including
/// every error, to [`scan`].
#[inline(always)]
#[expect(clippy::indexing_slicing, reason = "the index of a group is below W")]
const fn groups<const W: usize>(s: &str) -> Option<Groups<W>> {
    let mut bytes = s.as_bytes();
    let mut neg = false;
    if let [sign @ (b'-' | b'+'), rest @ ..] = bytes {
        neg = *sign == b'-';
        bytes = rest;
    }
    let (mut words, mut last, mut word, mut room) = ([0; W], 0, 0u64, 19u32);
    let (mut n, mut point) = (0i64, -1i64);
    loop {
        if room >= 8
            && let Some((chunk, rest)) = bytes.split_first_chunk::<8>()
            && let Some(v) = eight(*chunk)
        {
            word = word * 100_000_000 + v;
            room -= 8;
            n += 8;
            bytes = rest;
            continue;
        }
        match bytes {
            [d @ b'0'..=b'9', rest @ ..] => {
                if room == 0 {
                    if last == W - 1 {
                        return None;
                    }
                    words[last] = word;
                    last += 1;
                    word = 0;
                    room = 19;
                }
                word = word * 10 + (*d - b'0') as u64;
                room -= 1;
                n += 1;
                bytes = rest;
            }
            [b'.', rest @ ..] if point < 0 => {
                point = n;
                bytes = rest;
            }
            _ => break,
        }
    }
    if n == 0 {
        return None;
    }
    let mut e = if point < 0 { 0 } else { point - n };
    if let [b'e' | b'E', rest @ ..] = bytes {
        bytes = rest;
        let mut down = false;
        if let [sign @ (b'-' | b'+'), rest @ ..] = bytes {
            down = *sign == b'-';
            bytes = rest;
        }
        if bytes.is_empty() || bytes.len() > 9 {
            return None;
        }
        let mut exp = 0i64;
        while let [d @ b'0'..=b'9', rest @ ..] = bytes {
            exp = exp * 10 + (*d - b'0') as i64;
            bytes = rest;
        }
        e += if down { -exp } else { exp };
    }
    if !bytes.is_empty() {
        return None;
    }
    words[last] = word;
    Some(Groups {
        neg,
        words,
        last,
        len: 19 - room,
        e,
    })
}

/// Read a number with at most 38 digits. Return its sign, coefficient and
/// quantum.
#[inline]
pub(crate) const fn short(s: &str) -> Option<(bool, u128, i64)> {
    // The lanes need wide registers. One group at a time is faster without.
    if cfg!(target_pointer_width = "64") {
        let (neg, bytes) = sign(s.as_bytes());
        if let Some((m, e)) = lanes_of_digits(bytes) {
            return Some((neg, m, e));
        }
    }
    grouped(s)
}

/// [`short`] outside constant expressions, using vectors if the CPU has them.
#[cfg_attr(
    not(target_arch = "x86_64"),
    expect(
        clippy::missing_const_for_fn,
        reason = "other targets do not have vectors yet"
    )
)]
#[inline]
pub(crate) fn short_runtime(s: &str) -> Option<(bool, u128, i64)> {
    #[cfg(target_arch = "x86_64")]
    if let Some(z) = crate::simd::short(s) {
        return Some(z);
    }
    short(s)
}

/// [`short`] one group of digits at a time, for the longest input and for
/// 32-bit targets.
const fn grouped(s: &str) -> Option<(bool, u128, i64)> {
    let Some(g) = groups::<2>(s) else { return None };
    let [high, low] = g.words;
    let m = if g.last == 0 {
        high as u128
    } else {
        high as u128 * 10u64.pow(g.len) as u128 + low as u128
    };
    Some((g.neg, m, g.e))
}

/// Read a number with at most 76 digits. Every such integer fits 256 bits.
#[expect(clippy::indexing_slicing, reason = "the loop ends at the last group")]
const fn long(s: &str) -> Option<Value> {
    let Some(g) = groups::<4>(s) else { return None };
    let (mut m, mut i) = ([g.words[0], 0, 0, 0], 1);
    while i <= g.last {
        let ten = 10u64.pow(if i == g.last { g.len } else { 19 });
        m = limbs::scale(m, ten, g.words[i]).0;
        i += 1;
    }
    let [a, b, c, d] = m;
    let m = Wide::from_limbs([a, b, c, d, 0, 0, 0, 0]);
    Some(Value::new(g.neg, m, g.e))
}

/// Read a number of any length that [`short`] rejects.
pub(crate) const fn general(s: &str, strict: bool) -> Result<(Kind, Value), ParseError> {
    match long(s) {
        Some(v) => Ok((Kind::Finite, v)),
        None => scan(s, strict),
    }
}

/// Parse an untyped literal.
#[cfg(feature = "alloc")]
pub(crate) const fn parse(s: &str) -> Result<(Kind, Value), ParseError> {
    match short(s) {
        Some(z) => Ok((Kind::Finite, number(z))),
        None => general(s, true),
    }
}

/// Extend the result of [`short`].
#[inline]
const fn number((neg, m, e): (bool, u128, i64)) -> Value {
    Value::new(neg, crate::traits::integer::extend(m), e)
}

/// Scan every byte, keeping only enough leading digits for any destination.
/// Trailing discarded zeros still contribute to the preferred exponent.
/// A strict scan rejects exponents beyond the supported range, even for zero.
pub(crate) const fn scan(s: &str, strict: bool) -> Result<(Kind, Value), ParseError> {
    let (neg, kind, s) = prefix(s);
    if matches!(kind, Kind::Infinite) {
        return Ok((kind, Value::new(neg, Wide::ZERO, 0)));
    }
    let finite = matches!(kind, Kind::Finite);
    let (mut point, mut any, mut tail) = (false, false, false);
    let (mut n, mut exp) = (0, 0i64);
    let (mut m, mut word, mut len) = (Wide::ZERO, 0u64, 0u32);
    let mut bytes = s.as_bytes();
    while let [b, rest @ ..] = bytes {
        // Stay within the 19-digit word and the 78-digit guard.
        // Leading zeros do not start a significant word. Beyond the guard
        // the whole chunk contributes only to the exponent and sticky bit.
        if ((n <= 70 && len <= 11 && (n != 0 || *b != b'0')) || n == 78)
            && let Some((chunk, suffix)) = bytes.split_first_chunk::<8>()
            && let Some(v) = eight(*chunk)
        {
            bytes = suffix;
            any = true;
            if n == 78 {
                exp += if point { 0 } else { 8 };
                tail |= v != 0;
            } else {
                exp -= if point { 8 } else { 0 };
                word = word * 100_000_000 + v;
                len += 8;
                n += 8;
                if len == 19 {
                    m = append(m, word, len);
                    word = 0;
                    len = 0;
                }
            }
            continue;
        }
        bytes = rest;
        match *b {
            b'0'..=b'9' => {
                any = true;
                exp -= point as i64;
                if n == 78 {
                    exp += 1;
                    tail |= *b != b'0';
                } else if n != 0 || *b != b'0' {
                    word = word * 10 + (*b - b'0') as u64;
                    len += 1;
                    n += 1;
                    if len == 19 {
                        m = append(m, word, len);
                        word = 0;
                        len = 0;
                    }
                }
            }
            b'.' if !point && finite => point = true,
            b'e' | b'E' if finite => {
                // The accepted exponent marker is a one-byte ASCII character.
                let suffix = s.split_at(s.len() - rest.len()).1;
                match exponent(suffix) {
                    Ok(e) => exp += e,
                    Err(e) => return Err(e),
                }
                break;
            }
            _ => return Err(ParseError),
        }
    }
    if !any && finite {
        return Err(ParseError);
    }
    if len != 0 {
        m = append(m, word, len)
    }
    if strict && exp.unsigned_abs() > 1_000_000_000_009_999_999 {
        return Err(ParseError);
    }
    Ok((
        kind,
        Value {
            neg,
            m,
            e: exp,
            tail,
        },
    ))
}

/// Parse a finite operand before the fixed-point destination chooses its scale.
const fn finite_input(s: &str) -> Result<Value, ConversionError> {
    match short(s) {
        Some(z) => Ok(number(z)),
        None => long_input(s),
    }
}

/// [`finite_input`] outside constant expressions.
#[inline]
fn runtime_input(s: &str) -> Result<Value, ConversionError> {
    match short_runtime(s) {
        Some(z) => Ok(number(z)),
        None => long_input(s),
    }
}

/// Finite operand that the short scanners decline.
const fn long_input(s: &str) -> Result<Value, ConversionError> {
    match general(s, true) {
        Ok((Kind::Finite, v)) => Ok(v),
        Ok(_) => Err(ConversionError::NonFinite),
        Err(_) => Err(ConversionError::Invalid),
    }
}

/// Give all fixed-point destinations the same single-rounding parser.
macro_rules! fixed_parser {
    ($t:ident,ieee)=>{};
    ($t:ident $(<$($s:ident),+>)? $(where $prec:ident)?, $kind:ident)=>{
        impl$(<$(const $s:i16),+>)? crate::$t$(<$($s),+>)? $(where (): crate::NumericPrecision<$prec>)? {
            /// Parse a finite decimal exactly, allowing a change in quantum.
            ///
            /// # Errors
            ///
            /// Rejects malformed, nonfinite, inexact or overflowing input.
            pub fn parse_exact(s:&str)->Result<Self,ConversionError> {
                Self::fit(runtime_input(s)?,None)
            }
            /// [`Self::parse_exact`] in a constant expression.
            ///
            /// # Errors
            ///
            /// Rejects malformed, nonfinite, inexact or overflowing input.
            pub const fn const_parse_exact(s:&str)->Result<Self,ConversionError> {
                match finite_input(s){Ok(v)=>Self::fit(v,None),Err(e)=>Err(e)}
            }
            /// Parse and round once to the destination scale and precision.
            ///
            /// # Errors
            ///
            /// Rejects malformed or nonfinite input and overflow.
            pub fn parse_round(s:&str,mode:Rounding)->Result<Self,ConversionError> {
                Self::fit(runtime_input(s)?,Some(mode))
            }
            /// [`Self::parse_round`] in a constant expression.
            ///
            /// # Errors
            ///
            /// Rejects malformed or nonfinite input and overflow.
            pub const fn const_parse_round(s:&str,mode:Rounding)->Result<Self,ConversionError> {
                match finite_input(s){Ok(v)=>Self::fit(v,Some(mode)),Err(e)=>Err(e)}
            }
            /// Parse exactly, preserving both the stored exponent and zero sign.
            ///
            /// # Errors
            ///
            /// Also rejects a changed exponent or loss of a negative zero.
            pub fn parse_quantum(s:&str)->Result<Self,ConversionError> {
                Self::fit_quantum(runtime_input(s)?)
            }
            /// [`Self::parse_quantum`] in a constant expression.
            ///
            /// # Errors
            ///
            /// Also rejects a changed exponent or loss of a negative zero.
            pub const fn const_parse_quantum(s:&str)->Result<Self,ConversionError> {
                match finite_input(s){Ok(v)=>Self::fit_quantum(v),Err(e)=>Err(e)}
            }
            /// Require the stored exponent and the sign of zero to survive.
            const fn fit_quantum(v:Value)->Result<Self,ConversionError> {
                let x=match Self::fit(v,None){Ok(x)=>x,Err(e)=>return Err(e)};
                match x.finite_value(){
                    Some(y) if y.e==v.e && y.neg==v.neg=>Ok(x),
                    _=>Err(ConversionError::Inexact),
                }
            }
        }
    };
}
crate::traits::decompose::formats!(fixed_parser);

#[cfg(test)]
mod tests;
