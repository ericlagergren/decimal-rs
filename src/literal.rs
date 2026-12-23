//! Streaming input and output for bounded decimal representations.

use core::{fmt, fmt::Write};

use crate::{
    Kind, ParseError, Rounding,
    bounded::{Value, Wide},
    interchange::Decoded,
};

/// Split off a sign and a possible special-value prefix. A failed
/// UTF-8 boundary check leaves the text for the digit scanner to reject.
pub(crate) fn prefix(s: &str) -> (bool, Kind, &str) {
    let neg = s.starts_with('-');
    let s = s.strip_prefix(['+', '-']).unwrap_or(s);
    if s.eq_ignore_ascii_case("inf") || s.eq_ignore_ascii_case("infinity") {
        return (neg, Kind::Infinite, "");
    }
    if let Some((tag, rest)) = s.split_at_checked(4)
        && tag.eq_ignore_ascii_case("snan")
    {
        return (neg, Kind::Signaling, rest);
    }
    if let Some((tag, rest)) = s.split_at_checked(3)
        && tag.eq_ignore_ascii_case("nan")
    {
        return (neg, Kind::Quiet, rest);
    }
    (neg, Kind::Finite, s)
}

/// Scan every byte, keeping only enough leading digits for any destination.
/// Trailing discarded zeros still contribute to the preferred exponent.
pub(crate) fn parse(s: &str) -> Result<(Kind, Value), ParseError> {
    let (neg, kind, s) = prefix(s);
    if kind == Kind::Infinite {
        return Ok((kind, Value::new(neg, Wide::ZERO, 0)));
    }
    let mut point = false;
    let mut any = false;
    let mut n = 0;
    let mut exp = 0i64;
    let mut m = Wide::ZERO;
    let mut tail = false;
    for (i, b) in s.bytes().enumerate() {
        match b {
            b'0'..=b'9' => {
                any = true;
                exp -= i64::from(point);
                if n == 78 {
                    exp += 1;
                    tail |= b != b'0';
                } else if n != 0 || b != b'0' {
                    m = m * Wide::from(10) + Wide::from(b - b'0');
                    n += 1;
                }
            }
            b'.' if !point && kind == Kind::Finite => point = true,
            b'e' | b'E' if kind == Kind::Finite => {
                let e = s
                    .get(i + 1..)
                    .ok_or(ParseError)?
                    .parse::<i64>()
                    .map_err(|_| ParseError)?;
                exp = exp.checked_add(e).ok_or(ParseError)?;
                break;
            }
            _ => return Err(ParseError),
        }
    }
    if (!any && kind == Kind::Finite) || exp.unsigned_abs() > 1_000_000_000_009_999_999 {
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
struct Buffer {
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
    fn text(&self) -> Result<&str, fmt::Error> {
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
