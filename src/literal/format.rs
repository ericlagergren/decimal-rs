//! Decimal digits and exponents to text.

use core::{fmt, fmt::Write};

use crate::{
    Kind, Rounding,
    bounded::{Value, Wide},
    fixed::rescaled,
    interchange::{Decoded, Fields, split_group},
    limbs::{self, Limbs, Tables},
};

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

/// Exact engineering notation for a decoded interchange word.
pub(crate) struct Engineering(pub(crate) Fields);

impl fmt::Display for Engineering {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let x = self.0;
        if x.kind != Kind::Finite {
            return x.display(f, None);
        }
        let mut digits = Buffer::default();
        digits.integer(x.wide().m)?;
        let d = digits.text()?;
        let adjusted = x.exp + d.len() as i64 - 1;
        let mut suffix = Buffer::default();
        let exponent = if x.exp <= 0 && adjusted >= -6 {
            0
        } else if x.coeff.is_zero() {
            // Round the exponent up so zero keeps its original quantum.
            (adjusted + 2).div_euclid(3) * 3
        } else {
            adjusted.div_euclid(3) * 3
        };
        if exponent != 0 {
            write!(suffix, "E{exponent:+}")?;
        }
        let fraction = (exponent - x.exp).max(0) as usize;
        write_digits(
            f,
            x.neg,
            d,
            adjusted - exponent + 1,
            fraction,
            suffix.text()?,
        )
    }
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
mod tests;
