//! Streaming input and output for bounded decimal representations.

use core::{fmt, fmt::Write, num::IntErrorKind};

use crate::{
    ConversionError, Kind, ParseError, Rounding,
    bounded::{Value, Wide},
    fixed::rescaled,
    interchange::{Decoded, split_group},
    limbs::{self, Limbs, Tables},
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
    Value::new(neg, crate::integer::extend(m), e)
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
crate::decompose::formats!(fixed_parser);

/// Write padding directly to the caller's formatter, even at a large precision.
fn repeat(f: &mut fmt::Formatter<'_>, ch: char, n: usize) -> fmt::Result {
    for _ in 0..n {
        f.write_char(ch)?;
    }
    Ok(())
}

/// Produce a decimal expansion with at most 78 explicit digits. Long
/// runs of leading or trailing zeros are streamed to the destination.
pub(crate) fn display(x: Decoded, f: &mut fmt::Formatter<'_>, fixed: bool) -> fmt::Result {
    if x.kind != Kind::Finite {
        return special(x.kind, x.neg, x.coeff, x.coeff != 0, f);
    }
    if let Some(done) = plain_short(x.neg, x.coeff, x.exp, f, fixed) {
        return done;
    }
    finite(x.wide(), f, fixed)
}

/// All two-digit strings.
const PAIRS: [[u8; 2]; 100] = {
    let mut table = [[0; 2]; 100];
    let mut i = 0;
    while i < 100 {
        #[expect(clippy::indexing_slicing, reason = "the loop condition bounds i")]
        {
            table[i] = [b'0' + (i / 10) as u8, b'0' + (i % 10) as u8];
        }
        i += 1;
    }
    table
};

/// Fill the whole slice with decimal digits, two at a time from the right.
#[inline]
pub(crate) fn put(out: &mut [u8], mut n: u64) {
    let mut pairs = out.rchunks_exact_mut(2);
    for pair in &mut pairs {
        #[expect(clippy::indexing_slicing, reason = "a remainder modulo 100")]
        pair.copy_from_slice(&PAIRS[(n % 100) as usize]);
        n /= 100;
    }
    if let [first] = pairs.into_remainder() {
        *first = b'0' + (n % 10) as u8;
    }
}

/// Write the digits of top × 10^(36 K) and of the K lower groups of 36
/// digits, the most significant first. Return their number.
#[inline(always)]
fn put_groups<const K: usize>(out: &mut [u8], top: u128, lower: [u128; K]) -> Option<usize> {
    let n = crate::bounded::compact::compact_digits(top);
    let (mut rest, mut at) = (top, n);
    while rest > u128::from(u64::MAX) {
        let (high, low) = split_group(rest);
        put(out.get_mut(at - 18..at)?, low);
        rest = high;
        at -= 18;
    }
    put(out.get_mut(..at)?, rest as u64);
    at = n;
    for group in lower {
        let (high, low) = split_group(group);
        put(out.get_mut(at..at + 18)?, high as u64);
        put(out.get_mut(at + 18..at + 36)?, low);
        at += 36;
    }
    Some(at)
}

/// Round to a multiple of 10^finest, with ties to even. Return the
/// coefficient and its exponent.
#[inline]
fn rounded<const N: usize>(neg: bool, m: [u64; N], e: i64, finest: i64) -> Option<([u64; N], i64)>
where
    Limbs: Tables<N>,
{
    if e >= finest {
        return Some((m, e));
    }
    let m = rescaled(neg, m, finest - e, Some(Rounding::HalfEven)).ok()?;
    Some((m, finest))
}

/// Exponent of the last digit to print, if there is a precision.
fn finest(f: &fmt::Formatter<'_>) -> Option<i64> {
    f.precision()
        .map_or(Some(i64::MIN), |p| Some(-i64::try_from(p).ok()?))
}

/// Render a coefficient of up to 128 bits. None if the text is too long for
/// the buffer.
pub(crate) fn plain_short(
    neg: bool,
    m: u128,
    e: i64,
    f: &mut fmt::Formatter<'_>,
    fixed: bool,
) -> Option<fmt::Result> {
    let (m, e) = rounded(neg, limbs::unpair::<2>(m), e, finest(f)?)?;
    plain::<96, 0>(neg, (limbs::pair(m), []), e, f, fixed)
}

/// Write a finished magnitude with its sign and padding.
#[inline]
fn emit(
    f: &mut fmt::Formatter<'_>,
    neg: bool,
    out: &mut [u8],
    begin: usize,
    end: usize,
) -> Option<fmt::Result> {
    if f.width().is_some() || f.sign_plus() {
        let text = core::str::from_utf8(out.get(begin..end)?).ok()?;
        return Some(f.pad_integral(!neg, "", text));
    }
    let begin = begin.checked_sub(usize::from(neg))?;
    if neg {
        *out.get_mut(begin)? = b'-';
    }
    let text = core::str::from_utf8(out.get(begin..end)?).ok()?;
    Some(f.write_str(text))
}

/// Write an exponent and return the end of the text.
fn put_exponent(out: &mut [u8], mut end: usize, mark: &[u8], e: i64) -> Option<usize> {
    out.get_mut(end..end + mark.len())?.copy_from_slice(mark);
    end += mark.len();
    let power = e.unsigned_abs();
    let k = crate::bounded::compact::compact_digits(u128::from(power));
    put(out.get_mut(end..end + k)?, power);
    Some(end + k)
}

/// Render a coefficient above 128 bits like [`plain_short`].
fn plain_wide(
    neg: bool,
    m: [u64; 4],
    e: i64,
    f: &mut fmt::Formatter<'_>,
    fixed: bool,
) -> Option<fmt::Result> {
    let (m, e) = rounded(neg, m, e, finest(f)?)?;
    if let [a, b, 0, 0] = m {
        return plain::<96, 0>(neg, (limbs::pair([a, b]), []), e, f, fixed);
    }
    let (q, low) = limbs::split_half(m);
    if let [a, b, 0, 0] = q {
        return plain::<152, 1>(neg, (limbs::pair([a, b]), [low]), e, f, fixed);
    }
    let (q, middle) = limbs::split_half(q);
    plain::<152, 2>(neg, (limbs::pair(q), [middle, low]), e, f, fixed)
}

/// Render a number that has no digits beyond the precision in one write.
/// Return None if the text does not fit in the buffer. The coefficient is
/// split as in [`put_groups`].
fn plain<const SIZE: usize, const K: usize>(
    neg: bool,
    (top, lower): (u128, [u128; K]),
    e: i64,
    f: &mut fmt::Formatter<'_>,
    fixed: bool,
) -> Option<fmt::Result> {
    let precision = f.precision();
    // The digits start here. Everything else is already a zero, so
    // leading and trailing zeros only move the ends.
    const START: usize = 48;
    let mut out = [b'0'; SIZE];
    let n = put_groups(out.get_mut(START..)?, top, lower)?;
    let (mut begin, mut end) = (START, START + n);

    let adjusted = e.checked_add(n as i64 - 1)?;
    if !fixed && precision.is_none() && (e > 0 || adjusted < -6) {
        if n > 1 {
            begin -= 1;
            *out.get_mut(begin)? = *out.get(START)?;
            *out.get_mut(START)? = b'.';
        }
        let sign = if adjusted < 0 { b'-' } else { b'+' };
        end = put_exponent(&mut out, end, &[b'E', sign], adjusted)?;
    } else if e < 0 {
        // Without leading zeros the integer digits move left by one.
        match usize::try_from(adjusted + 1) {
            Ok(whole @ 1..) => {
                begin -= 1;
                out.copy_within(START..START + whole, begin);
                *out.get_mut(begin + whole)? = b'.';
            }
            _ => {
                let zeros = usize::try_from(-(adjusted + 1)).ok()?;
                begin = begin.checked_sub(zeros.checked_add(2)?)?;
                *out.get_mut(begin + 1)? = b'.';
            }
        }
    } else if top != 0 {
        end = end.checked_add(usize::try_from(e).ok()?)?;
    }
    if let Some(p) = precision {
        let places = usize::try_from(-e).unwrap_or(0);
        if places == 0 && p > 0 {
            *out.get_mut(end)? = b'.';
            end += 1;
        }
        end = end.checked_add(p.checked_sub(places)?)?;
    }
    emit(f, neg, &mut out, begin, end)
}

/// Render one digit before the point and an exponent, in one write.
fn exponential<const SIZE: usize, const K: usize>(
    neg: bool,
    (top, lower): (u128, [u128; K]),
    e: i64,
    f: &mut fmt::Formatter<'_>,
    marker: u8,
) -> Option<fmt::Result> {
    const START: usize = 2;
    let mut out = [b'0'; SIZE];
    let n = put_groups(out.get_mut(START..)?, top, lower)?;
    // A carry past the precision leaves one more digit, which is a zero.
    let fraction = f.precision().unwrap_or(n - 1);
    let mut end = START + 1;
    if fraction > 0 {
        *out.get_mut(START - 1)? = *out.get(START)?;
        *out.get_mut(START)? = b'.';
        end = end.checked_add(fraction)?;
    }
    let begin = START - usize::from(fraction > 0);
    let e = if top == 0 { 0 } else { e + n as i64 - 1 };
    let mark = if e < 0 { [marker, b'-'] } else { [marker, 0] };
    let mark = mark.get(..1 + usize::from(e < 0))?;
    end = put_exponent(&mut out, end, mark, e)?;
    emit(f, neg, &mut out, begin, end)
}

/// Render a signed diagnostic of either interchange width.
pub(crate) fn special(
    kind: Kind,
    neg: bool,
    coeff: impl fmt::Display,
    nonzero: bool,
    f: &mut fmt::Formatter<'_>,
) -> fmt::Result {
    let label = match kind {
        Kind::Infinite => "Infinity",
        Kind::Signaling => "sNaN",
        _ => "NaN",
    };
    let mut buf = Buffer::default();
    buf.write_str(label)?;
    if nonzero {
        write!(buf, "{}", coeff)?;
    }
    f.pad_integral(!neg, "", buf.text()?)
}
/// Stream a finite value without narrowing a wide coefficient.
pub(crate) fn finite(x: Value, f: &mut fmt::Formatter<'_>, fixed: bool) -> fmt::Result {
    let done = match x.m.into_limbs() {
        [a, b, 0, 0, 0, 0, 0, 0] => plain_short(x.neg, limbs::pair([a, b]), x.e, f, fixed),
        [a, b, c, d, 0, 0, 0, 0] => plain_wide(x.neg, [a, b, c, d], x.e, f, fixed),
        _ => None,
    };
    if let Some(done) = done {
        return done;
    }
    streamed(x, f, fixed)
}

/// Write each part of the text separately, whatever its length.
fn streamed(x: Value, f: &mut fmt::Formatter<'_>, fixed: bool) -> fmt::Result {
    let mut m = x.m;
    let mut e = x.e;
    let precision = f.precision();
    if let Some(p) = precision {
        let cut = -e - i64::try_from(p).unwrap_or(i64::MAX);
        if cut > 0 {
            let (q, lost, half) = x.cut(cut);
            m = q;
            if lost && Rounding::HalfEven.increment(x.neg, (m % Wide::from(10)).wrapping_to(), half)
            {
                m += Wide::ONE;
            }
            e += cut;
        }
    }
    let mut digits = Buffer::default();
    digits.integer(m)?;
    let d = digits.text()?;
    let adjusted = e + d.len() as i64 - 1;
    if !fixed && precision.is_none() && (e > 0 || adjusted < -6) {
        let mut b = Buffer::default();
        let (first, rest) = d.split_at_checked(1).ok_or(fmt::Error)?;
        b.write_str(first)?;
        if !rest.is_empty() {
            b.write_char('.')?;
            b.write_str(rest)?;
        }
        write!(b, "E{adjusted:+}")?;
        return f.pad_integral(!x.neg, "", b.text()?);
    }
    let pos = if m.is_zero() { 1 } else { adjusted + 1 };
    let fraction = precision.unwrap_or((-e).max(0) as usize);
    write_digits(f, x.neg, d, pos, fraction, "")
}

/// Render exponential notation with one leading digit. Rounding can
/// change the exponent when all retained digits are nines.
pub(crate) fn scientific(x: Decoded, f: &mut fmt::Formatter<'_>, marker: char) -> fmt::Result {
    if x.kind != Kind::Finite {
        return display(x, f, false);
    }
    scientific_finite(x.wide(), f, marker)
}

/// Round to the precision and render with [`exponential`]. None if the text
/// is too long for the buffer.
fn exponential_text(x: Value, f: &mut fmt::Formatter<'_>, marker: char) -> Option<fmt::Result> {
    let marker = u8::try_from(marker).ok()?;
    let n = crate::bounded::digits(x.m);
    let finest = match f.precision() {
        Some(p) => (x.e + n - 1).checked_sub(i64::try_from(p).ok()?)?,
        None => i64::MIN,
    };
    let [a, b, c, d, 0, 0, 0, 0] = x.m.into_limbs() else {
        return None;
    };
    if c | d == 0 {
        let (m, e) = rounded(x.neg, [a, b], x.e, finest)?;
        return exponential::<96, 0>(x.neg, (limbs::pair(m), []), e, f, marker);
    }
    let (m, e) = rounded(x.neg, [a, b, c, d], x.e, finest)?;
    if let [a, b, 0, 0] = m {
        return exponential::<96, 0>(x.neg, (limbs::pair([a, b]), []), e, f, marker);
    }
    let (q, low) = limbs::split_half(m);
    if let [a, b, 0, 0] = q {
        return exponential::<152, 1>(x.neg, (limbs::pair([a, b]), [low]), e, f, marker);
    }
    let (q, middle) = limbs::split_half(q);
    exponential::<152, 2>(x.neg, (limbs::pair(q), [middle, low]), e, f, marker)
}

/// Place the decimal point after the leading digit, even for full-width
/// fixed coefficients. A rounding carry can advance the exponent.
pub(crate) fn scientific_finite(x: Value, f: &mut fmt::Formatter<'_>, marker: char) -> fmt::Result {
    if let Some(done) = exponential_text(x, f, marker) {
        return done;
    }
    streamed_exponential(x, f, marker)
}

/// Write each part of the text separately, whatever its length.
fn streamed_exponential(x: Value, f: &mut fmt::Formatter<'_>, marker: char) -> fmt::Result {
    let mut m = x.m;
    let n = crate::bounded::digits(m) as usize - 1;
    let mut e = if m.is_zero() { 0 } else { x.e + n as i64 };
    let p = f.precision().unwrap_or(n);
    if p < n {
        let (q, lost, half) = x.cut((n - p) as i64);
        m = q;
        if lost && Rounding::HalfEven.increment(x.neg, (m % Wide::from(10)).wrapping_to(), half) {
            m += Wide::ONE;
        }
        if crate::bounded::digits(m) as usize > p + 1 {
            m /= Wide::from(10);
            e += 1;
        }
    }
    let mut d = Buffer::default();
    d.integer(m)?;
    let mut suffix = Buffer::default();
    write!(suffix, "{marker}{e}")?;
    write_digits(f, x.neg, d.text()?, 1, p, suffix.text()?)
}

/// Stream padding and zero runs, including precisions larger than the
/// stack buffer. Width includes the exponent and the optional sign.
fn write_digits(
    f: &mut fmt::Formatter<'_>,
    neg: bool,
    d: &str,
    pos: i64,
    fraction: usize,
    suffix: &str,
) -> fmt::Result {
    let width = pos.max(1) as usize
        + suffix.len()
        + fraction
        + usize::from(fraction > 0)
        + usize::from(neg || f.sign_plus());
    let pad = f.width().unwrap_or(0).saturating_sub(width);
    let left = if f.sign_aware_zero_pad() {
        0
    } else {
        match f.align() {
            Some(fmt::Alignment::Left) => 0,
            Some(fmt::Alignment::Center) => pad / 2,
            _ => pad,
        }
    };
    repeat(f, f.fill(), left)?;
    if neg {
        f.write_char('-')?;
    } else if f.sign_plus() {
        f.write_char('+')?;
    }
    if f.sign_aware_zero_pad() {
        repeat(f, '0', pad)?;
    }
    let (whole, rest) = d
        .split_at_checked((pos.max(0) as usize).min(d.len()))
        .ok_or(fmt::Error)?;
    if pos <= 0 {
        f.write_char('0')?;
    } else {
        f.write_str(whole)?;
        repeat(f, '0', (pos as usize).saturating_sub(d.len()))?;
    }
    if fraction > 0 {
        f.write_char('.')?;
        let zeros = ((-pos).max(0) as usize).min(fraction);
        repeat(f, '0', zeros)?;
        f.write_str(rest)?;
        repeat(f, '0', fraction.saturating_sub(zeros + rest.len()))?;
    }
    f.write_str(suffix)?;
    if !f.sign_aware_zero_pad() {
        repeat(f, f.fill(), pad - left)?;
    }
    Ok(())
}

/// Scratch space for a signless significand and an optional exponent.
pub(crate) struct Buffer {
    /// ASCII digits and punctuation.
    bytes: [u8; 104],
    /// Initialized prefix.
    len: usize,
}

impl Default for Buffer {
    fn default() -> Self {
        Self {
            bytes: [0; 104],
            len: 0,
        }
    }
}

impl Buffer {
    /// Append an integer.
    fn integer(&mut self, m: Wide) -> fmt::Result {
        let out = self.bytes.get_mut(self.len..).ok_or(fmt::Error)?;
        let n = match m.into_limbs() {
            [a, b, 0, 0, 0, 0, 0, 0] => put_groups(out, limbs::pair([a, b]), []),
            [a, b, c, d, 0, 0, 0, 0] => {
                let (q, low) = limbs::split_half([a, b, c, d]);
                let (q, middle) = limbs::split_half(q);
                if limbs::is_zero(&q) {
                    put_groups(out, middle, [low])
                } else {
                    put_groups(out, limbs::pair(q), [middle, low])
                }
            }
            _ => return write!(self, "{m}"),
        };
        self.len += n.ok_or(fmt::Error)?;
        Ok(())
    }
    /// Borrow the initialized bytes as a string.
    pub(crate) fn text(&self) -> Result<&str, fmt::Error> {
        core::str::from_utf8(self.bytes.get(..self.len).ok_or(fmt::Error)?).map_err(|_| fmt::Error)
    }
}

impl Write for Buffer {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let end = self.len + s.len();
        self.bytes
            .get_mut(self.len..end)
            .ok_or(fmt::Error)?
            .copy_from_slice(s.as_bytes());
        self.len = end;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::format;

    use super::{
        Decoded, Kind, Value, Wide, display, eight, finite, fmt, grouped, lanes_of_digits, long,
        scan, scientific_finite, short, streamed, streamed_exponential,
    };

    /// Every byte at every position, with digits everywhere else.
    #[test]
    fn eight_digits_accepts_only_digits() {
        assert_eq!(eight(*b"12345678"), Some(12_345_678));
        for fill in *b"09" {
            for i in 0..8 {
                for b in 0..=u8::MAX {
                    let mut chunk = [fill; 8];
                    *chunk.get_mut(i).unwrap() = b;
                    let want = core::str::from_utf8(&chunk)
                        .ok()
                        .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
                        .and_then(|s| s.parse().ok());
                    assert_eq!(eight(chunk), want, "{chunk:?}");
                }
            }
        }
    }

    /// The short scanner may decline text but never disagrees with the
    /// general one. Cover word and chunk boundaries at every length.
    #[test]
    fn short_scan_matches_general_scan() {
        let digits = "9081726354445362718090817263544453627180";
        let mut accepted = 0;
        for sign in ["", "-", "+"] {
            for n in 0..=digits.len() {
                for point in 0..=n + 1 {
                    for tail in [
                        "",
                        "e0",
                        "E+12",
                        "e-999999999",
                        "e1234567890",
                        "e",
                        "e+",
                        "e1x",
                        ".",
                        "x",
                    ] {
                        let (a, b) = digits[..n].split_at(point.min(n));
                        let dot = if point > n { "" } else { "." };
                        let s = format!("{sign}{a}{dot}{b}{tail}");
                        let Some((neg, m, e)) = short(&s) else {
                            // Text within the documented limits must not fall back.
                            assert!(
                                n == 0
                                    || n > 38
                                    || scan(&s, true).is_err()
                                    || tail == "e1234567890"
                            );
                            continue;
                        };
                        accepted += 1;
                        let (kind, v) = scan(&s, true).unwrap();
                        assert_eq!(kind, Kind::Finite, "{s}");
                        assert_eq!(
                            (v.neg, v.m, v.e, v.tail),
                            (neg, Wide::from(m), e, false),
                            "{s}"
                        );
                    }
                }
            }
        }
        assert!(accepted > 5_000);
    }

    #[test]
    fn group_boundaries_and_sticky_tail() {
        let digits = "901234567800000000".repeat(6);
        for len in 38..=digits.len() {
            let input = &digits[..len];
            let (kept, discarded) = input.split_at(len.min(78));
            let expected = kept
                .bytes()
                .fold(Wide::ZERO, |n, b| n * Wide::from(10) + Wide::from(b - b'0'));
            for point in 0..=len {
                let (a, b) = input.split_at(point);
                let s = format!("-000{a}.{b}e+5");
                let (_, v) = scan(&s, true).unwrap();
                assert_eq!(v.m, expected, "{s}");
                assert_eq!(v.e, 5 - b.len() as i64 + discarded.len() as i64, "{s}");
                assert_eq!(v.tail, discarded.bytes().any(|c| c != b'0'), "{s}");
                assert!(v.neg);
                assert!(scan(&format!("{a}x{b}"), false).is_err());
            }
        }
        for suffix in ["00000000", "00000001", "10000000"] {
            let s = format!("1.{}{suffix}", "0".repeat(77));
            let (_, v) = scan(&s, true).unwrap();
            assert_eq!(v.e, -77);
            assert_eq!(v.tail, suffix != "00000000");
        }
    }

    /// The same for numbers of up to four groups of digits.
    #[test]
    fn long_scan_matches_general_scan() {
        let digits = "90817263544453627180".repeat(4);
        let nines = "9".repeat(80);
        let zeros = format!("{}1{}", "0".repeat(19), "0".repeat(60));
        for digits in [&digits, &nines, &zeros] {
            for n in 0..=digits.len() {
                for point in 0..=n + 1 {
                    for tail in ["", "E+12", "e-999999999", "e1234567890", "e", "."] {
                        let (a, b) = digits[..n].split_at(point.min(n));
                        let dot = if point > n { "" } else { "." };
                        let s = format!("-{a}{dot}{b}{tail}");
                        let want = scan(&s, true);
                        let Some(v) = long(&s) else {
                            assert!(n == 0 || n > 76 || want.is_err() || tail == "e1234567890");
                            continue;
                        };
                        assert!(n <= 76);
                        let (kind, w) = want.unwrap();
                        assert_eq!(kind, Kind::Finite, "{s}");
                        assert_eq!((v.neg, v.m, v.e, v.tail), (w.neg, w.m, w.e, w.tail), "{s}");
                    }
                }
            }
        }
    }

    /// Which notation to use.
    #[derive(Clone, Copy)]
    enum Style {
        Fixed,
        General,
        Exponential,
    }

    /// Render in one write, or in the general way for reference.
    struct Text(Value, Style, bool);
    impl fmt::Display for Text {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            let &Self(x, style, reference) = self;
            match (style, reference) {
                (Style::Fixed, false) => finite(x, f, true),
                (Style::General, false) => finite(x, f, false),
                (Style::Exponential, false) => scientific_finite(x, f, 'e'),
                (Style::Fixed, true) => streamed(x, f, true),
                (Style::General, true) => streamed(x, f, false),
                (Style::Exponential, true) => streamed_exponential(x, f, 'e'),
            }
        }
    }

    /// Compare every option that changes the text.
    fn check(m: Wide, e: i64) {
        let n = format!("{m}").len();
        for neg in [false, true] {
            let v = Value::new(neg, m, e);
            for style in [Style::Fixed, Style::General, Style::Exponential] {
                // These would stream every zero.
                let long = e.abs() > 100;
                if long && matches!(style, Style::Fixed) {
                    continue;
                }
                let (x, y) = (Text(v, style, false), Text(v, style, true));
                assert_eq!(format!("{x}"), format!("{y}"), "{m}e{e}");
                assert_eq!(format!("{x:+}"), format!("{y:+}"), "{m}e{e}");
                assert_eq!(format!("{x:*^90}"), format!("{y:*^90}"), "{m}e{e}");
                if long && matches!(style, Style::General) {
                    continue;
                }
                let places = usize::try_from(-e).unwrap_or(0).min(200);
                let last = places.saturating_sub(1);
                for p in [0, 1, 2, 7, last, places, places + 3, n - 1, n, 45, 140] {
                    assert_eq!(format!("{x:.p$}"), format!("{y:.p$}"), "{m}e{e} {p}");
                    assert_eq!(
                        format!("{x:<+30.p$}"),
                        format!("{y:<+30.p$}"),
                        "{m}e{e} {p}"
                    );
                    assert_eq!(format!("{x:040.p$}"), format!("{y:040.p$}"), "{m}e{e} {p}");
                }
            }
        }
    }

    /// Compare the digits with ruint, and the text with the general code.
    #[test]
    fn text_matches_streamed_text() {
        let mut values = std::vec![(Wide::ONE << 128) - Wide::ONE, Wide::ONE << 128];
        values.extend([(Wide::ONE << 256) - Wide::ONE, Wide::ONE << 256]);
        let step = if cfg!(debug_assertions) { 7 } else { 1 };
        for k in (0..78).step_by(step) {
            let ten = Wide::from(10).pow(Wide::from(k));
            let sevens = ten / Wide::from(3) * Wide::from(7);
            // Half of a unit, with an even and an odd digit before it.
            let ties = [ten * Wide::from(25) / Wide::from(10), ten + (ten >> 1)];
            values.extend([ten - Wide::ONE, ten, ten + Wide::ONE, sevens]);
            values.extend(ties);
        }
        for m in values {
            let digits = format!("{m}");
            if digits.len() > 78 {
                continue;
            }
            let x = Text(Value::new(false, m, 0), Style::Fixed, false);
            assert_eq!(format!("{x}"), digits);
            for e in (-90..=30).step_by(step) {
                check(m, e);
            }
            for e in [-1_572_932, -6176, 6111, 1_572_795] {
                check(m, e);
            }
        }
    }

    /// Replace each byte in turn at every length that the lanes take and at
    /// the first ones that they decline.
    #[test]
    fn lanes_match_groups() {
        let check = |s: &str| {
            let want = grouped(s);
            assert_eq!(short(s), want, "{s:?}");
            // The dispatch depends on the target, so call the lanes directly.
            if let Some((m, e)) = lanes_of_digits(s.as_bytes()) {
                assert_eq!(want, Some((false, m, e)), "{s:?}");
            }
        };
        let digits = "3141592653589793238462643383279502";
        for tail in ["", "e5", "E-123456789", "e+1234567890"] {
            for n in 0..=digits.len() {
                for point in 0..=n {
                    // The point replaces a digit, so that n stays the length.
                    let (a, b) = digits[..n].split_at(point);
                    let dot = if b.is_empty() { "" } else { "." };
                    let text = format!("{a}{dot}{}{tail}", b.get(1..).unwrap_or(""));
                    check(&text);
                    let used = if b.is_empty() { n } else { n - 1 };
                    if used > 0 && n <= 32 && tail.len() < 12 {
                        assert!(lanes_of_digits(text.as_bytes()).is_some(), "{text}");
                    }
                    for i in 0..text.len() {
                        for b in 0..=0x7fu8 {
                            if tail.is_empty() || b"09+-./:eEu \0".contains(&b) {
                                check(&format!(
                                    "{}{}{}",
                                    &text[..i],
                                    char::from(b),
                                    &text[i + 1..]
                                ));
                            }
                        }
                    }
                }
            }
        }
        // Bytes above the ASCII range never pass for digits.
        for s in [
            "1\u{b0}2",
            "\u{ff10}",
            "12345678901234\u{b1}",
            "-\u{80}.5",
            "1e\u{b1}",
        ] {
            assert_eq!(short(s), None, "{s}");
        }
    }

    /// Native coefficients enter the same code by another way.
    #[test]
    fn native_text_matches_streamed_text() {
        struct Shown(Decoded, bool);
        impl fmt::Display for Shown {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                display(self.0, f, self.1)
            }
        }
        for k in 0..39 {
            for m in [10u128.pow(k), 10u128.pow(k) - 1, u128::MAX - u128::from(k)] {
                for e in -60..=60 {
                    let x = Decoded::finite(k % 2 == 0, m, e);
                    let (a, b) = (Shown(x, false), Text(x.wide(), Style::General, true));
                    assert_eq!(format!("{a}|{a:.2}"), format!("{b}|{b:.2}"));
                    let (a, b) = (Shown(x, true), Text(x.wide(), Style::Fixed, true));
                    assert_eq!(format!("{a}|{a:.2}"), format!("{b}|{b:.2}"));
                }
            }
        }
    }
}
