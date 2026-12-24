//! Streaming input and output for bounded decimal representations.

use core::{fmt, fmt::Write, num::IntErrorKind};

use crate::{
    ConversionError, Kind, ParseError, Rounding,
    bounded::{Value, Wide},
    interchange::Decoded,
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
/// Combine neighbors into two, four and then eight digits.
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
    let v = (v & 0x0f0f_0f0f_0f0f_0f0f).wrapping_mul(10 * 256 + 1) >> 8;
    let v = (v & 0x00ff_00ff_00ff_00ff).wrapping_mul(100 * 65_536 + 1) >> 16;
    Some((v & 0x0000_ffff_0000_ffff).wrapping_mul(10_000 * 4_294_967_296 + 1) >> 32)
}

/// Read a finite number with at most 38 digits, counting leading zeros,
/// and an exponent of at most nine digits. Return its sign, coefficient and
/// quantum. Leave everything else, including every error, to [`scan`].
#[inline]
pub(crate) const fn short(s: &str) -> Option<(bool, u128, i64)> {
    let mut bytes = s.as_bytes();
    let mut neg = false;
    if let [sign @ (b'-' | b'+'), rest @ ..] = bytes {
        neg = *sign == b'-';
        bytes = rest;
    }
    // The first word holds 19 digits once the second is in use.
    let (mut high, mut word, mut room, mut second) = (0u64, 0u64, 19u32, false);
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
                    if second {
                        return None;
                    }
                    second = true;
                    high = word;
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
    let m = if second {
        high as u128 * 10u64.pow(19 - room) as u128 + word as u128
    } else {
        word as u128
    };
    Some((neg, m, e))
}

/// Parse for a destination with an error channel.
pub(crate) const fn parse(s: &str) -> Result<(Kind, Value), ParseError> {
    match short(s) {
        Some((neg, m, e)) => Ok((Kind::Finite, Value::new(neg, crate::integer::extend(m), e))),
        None => scan(s, true),
    }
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
    match parse(s) {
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
            pub const fn parse_exact(s:&str)->Result<Self,ConversionError> {
                match finite_input(s){Ok(v)=>Self::fit(v,None),Err(e)=>Err(e)}
            }
            /// Parse and round once to the destination scale and precision.
            ///
            /// # Errors
            ///
            /// Rejects malformed or nonfinite input and overflow.
            pub const fn parse_round(s:&str,mode:Rounding)->Result<Self,ConversionError> {
                match finite_input(s){Ok(v)=>Self::fit(v,Some(mode)),Err(e)=>Err(e)}
            }
            /// Parse exactly, preserving both the stored exponent and zero sign.
            ///
            /// # Errors
            ///
            /// Also rejects a changed exponent or loss of a negative zero.
            pub const fn parse_quantum(s:&str)->Result<Self,ConversionError> {
                let v=match finite_input(s){Ok(v)=>v,Err(e)=>return Err(e)};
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
    if let Some(done) = plain(x.neg, x.coeff, x.exp, f, fixed) {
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
fn put(out: &mut [u8], mut n: u64) {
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

/// Render without any formatting options in one write. Return None if
/// there are options or the text does not fit in the buffer.
fn plain(
    neg: bool,
    m: u128,
    e: i64,
    f: &mut fmt::Formatter<'_>,
    fixed: bool,
) -> Option<fmt::Result> {
    if f.width().is_some() || f.precision().is_some() || f.sign_plus() {
        return None;
    }
    // The digits start here. Everything else is already a zero, so
    // leading and trailing zeros only move the ends.
    const START: usize = 48;
    let mut out = [b'0'; 96];
    let n = crate::bounded::compact::compact_digits(m);
    let (mut begin, mut end) = (START, START + n);
    let (mut rest, mut at) = (m, end);
    while rest > u128::from(u64::MAX) {
        let (high, low) = crate::interchange::split_group(rest);
        put(out.get_mut(at - 18..at)?, low);
        rest = high;
        at -= 18;
    }
    put(out.get_mut(START..at)?, rest as u64);

    let adjusted = e.checked_add(n as i64 - 1)?;
    if !fixed && (e > 0 || adjusted < -6) {
        if n > 1 {
            begin -= 1;
            *out.get_mut(begin)? = *out.get(START)?;
            *out.get_mut(START)? = b'.';
        }
        let sign = if adjusted < 0 { b'-' } else { b'+' };
        out.get_mut(end..end + 2)?.copy_from_slice(&[b'E', sign]);
        end += 2;
        let power = adjusted.unsigned_abs();
        let k = crate::bounded::compact::compact_digits(u128::from(power));
        put(out.get_mut(end..end + k)?, power);
        end += k;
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
    } else if m != 0 {
        end = end.checked_add(usize::try_from(e).ok()?)?;
    }
    if neg {
        begin = begin.checked_sub(1)?;
        *out.get_mut(begin)? = b'-';
    }
    let text = core::str::from_utf8(out.get(begin..end)?).ok()?;
    Some(f.write_str(text))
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
    if let Ok(m) = u128::try_from(x.m)
        && let Some(done) = plain(x.neg, m, x.e, f, fixed)
    {
        return done;
    }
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
    if let Ok(n) = u128::try_from(m) {
        write!(digits, "{n}")?;
    } else {
        write!(digits, "{m}")?;
    }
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

/// Place the decimal point after the leading digit, even for full-width
/// fixed coefficients. A rounding carry can advance the exponent.
pub(crate) fn scientific_finite(x: Value, f: &mut fmt::Formatter<'_>, marker: char) -> fmt::Result {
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
    write!(d, "{m}")?;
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

    use super::{Decoded, Kind, Wide, display, eight, fmt, scan, short};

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

    /// An explicit zero width selects the streaming formatter.
    #[test]
    fn plain_text_matches_streamed_text() {
        /// Choose the expansion that each family of types displays.
        struct Shown(Decoded, bool);
        impl fmt::Display for Shown {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                display(self.0, f, self.1)
            }
        }
        let mut values = std::vec![0, u128::from(u64::MAX), u128::from(u64::MAX) + 1, u128::MAX];
        for k in 0..39 {
            let ten = 10u128.pow(k);
            values.extend([ten - 1, ten, ten + 1, 7 * (ten / 3)]);
        }
        for m in values {
            for e in (-60..=60).chain([-6176, 6111, i64::from(i32::MIN), i64::from(i32::MAX)]) {
                for neg in [false, true] {
                    let x = Decoded::finite(neg, m, e);
                    for fixed in [false, true] {
                        // Fixed expansion streams every zero.
                        if fixed && e.abs() > 100 {
                            continue;
                        }
                        let x = Shown(x, fixed);
                        assert_eq!(format!("{x}"), format!("{x:0$}", 0));
                    }
                }
            }
        }
    }
}
