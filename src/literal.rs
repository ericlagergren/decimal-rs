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

/// Parse for a destination with an error channel. Reject exponents beyond
/// the supported range, even for zero.
pub(crate) const fn parse(s: &str) -> Result<(Kind, Value), ParseError> {
    match scan(s) {
        Ok((_, v)) if v.e.unsigned_abs() > 1_000_000_000_009_999_999 => Err(ParseError),
        result => result,
    }
}

/// Scan every byte, keeping only enough leading digits for any destination.
/// Trailing discarded zeros still contribute to the preferred exponent.
pub(crate) const fn scan(s: &str) -> Result<(Kind, Value), ParseError> {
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
    finite(x.wide(), f, fixed)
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
