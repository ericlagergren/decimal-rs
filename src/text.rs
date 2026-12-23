//! Decimal literals, formatting and JSON input.

use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use core::{
    fmt::{self, Write},
    str::FromStr,
};

use crate::{Context, Decimal, Kind, MAX_EXPONENT, MAX_PRECISION, ParseError, Small};

impl FromStr for Decimal {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, ParseError> {
        let x = Self::scan(s)?;
        if x.exp.unsigned_abs() > (MAX_EXPONENT + MAX_PRECISION as i64) as u64 {
            return Err(ParseError);
        }
        Ok(x)
    }
}

impl Decimal {
    /// Read a numeric string exactly. An exponent too long for an i64
    /// saturates outside every context, so the caller must round the result
    /// or reject it.
    pub(crate) fn scan(s: &str) -> Result<Self, ParseError> {
        let (neg, kind, s) = crate::literal::prefix(s);
        if kind == Kind::Infinite {
            return Ok(Self::INFINITY.with_sign(neg));
        }
        let mut point = None;
        let mut count = 0usize;
        // Accumulate in a word while scanning. On overflow
        // continue validating the syntax, then make a single
        // pass over the significand to build a BigUint.
        let mut value = Some(0u128);
        let mut exponent = 0i64;
        for (i, b) in s.bytes().enumerate() {
            match b {
                b'0'..=b'9' => {
                    count += 1;
                    value =
                        value.and_then(|v| v.checked_mul(10)?.checked_add(u128::from(b - b'0')));
                }
                b'.' if kind == Kind::Finite && point.is_none() => point = Some(count),
                b'e' | b'E' if kind == Kind::Finite => {
                    exponent = crate::literal::exponent(s.get(i + 1..).ok_or(ParseError)?)?;
                    break;
                }
                _ => return Err(ParseError),
            }
        }
        if count == 0 && kind == Kind::Finite {
            return Err(ParseError);
        }
        let exp = exponent
            .checked_sub((count - point.unwrap_or(count)) as i64)
            .ok_or(ParseError)?;
        let coeff = if let Some(n) = value {
            Small(n)
        } else {
            // The scan validated every byte. Feed numeric digits directly
            // to BigUint instead of allocating a second ASCII copy inside
            // parse_bytes. The exponent is outside the significand.
            let mut digits = Vec::with_capacity(count);
            for b in s.bytes() {
                match b {
                    b'e' | b'E' => break,
                    b'.' => continue,
                    _ => digits.push(b - b'0'),
                }
            }
            crate::coeff::from_digits(&digits).ok_or(ParseError)?.into()
        };
        Ok(Self {
            neg,
            coeff,
            exp,
            kind,
        })
    }
}

impl Decimal {
    /// Build the unsigned significand and optional exponent before sign
    /// padding.
    fn render(
        &self,
        scientific: Option<char>,
        precision: Option<usize>,
        engineering: bool,
    ) -> Result<String, fmt::Error> {
        let mut s = String::new();
        if !self.is_finite() {
            s.push_str(match self.kind {
                Kind::Infinite => "Infinity",
                Kind::Quiet => "NaN",
                _ => "sNaN",
            });
            if self.coeff != Small(0) {
                write!(s, "{}", self.coeff.as_big())?;
            }
            return Ok(s);
        }
        // The formatter supplies the sign. Only explicit precision needs
        // a mutable, unsigned copy for rounding.
        let mut rounded;
        let x = if let Some(p) = precision {
            if p >= MAX_PRECISION {
                return Err(fmt::Error);
            }
            rounded = self.abs();
            if scientific.is_some() {
                // Literals can carry exponents outside an arithmetic
                // context. Round only the significand, then restore the
                // original exponent plus any carry from rounding.
                let exp = rounded.exp;
                rounded.exp = 0;
                rounded = Context::new(p + 1).map_err(|_| fmt::Error)?.round(&rounded);
                rounded.exp += exp;
            } else {
                let mut c = Context::UNLIMITED;
                c.exact = false;
                rounded = c.quantize(&rounded, p as i64);
                if !rounded.is_finite() {
                    // A fixed-point expansion would exceed the coefficient limit.
                    return self.render(None, None, false);
                }
            }
            &rounded
        } else {
            self
        };
        let digits = match &x.coeff {
            Small(n) => n.to_string(),
            crate::Coeff::Large(n) => n.to_str_radix(10),
        };
        let adjusted = x.exp + digits.len() as i64 - 1;
        let sci = scientific.is_some() || x.exp > 0 || adjusted < -6 && precision.is_none();
        let mut e = if sci { adjusted } else { 0 };
        if scientific.is_some() && x.is_zero() {
            e = 0;
        }
        if engineering && sci {
            e = if x.is_zero() {
                (e + 2).div_euclid(3) * 3
            } else {
                e.div_euclid(3) * 3
            };
        }
        let pos = if scientific.is_some() && x.is_zero() {
            1
        } else {
            adjusted - e + 1
        };
        let count = digits.len();
        if pos <= 0 {
            s.reserve_exact(2 + (-pos) as usize + count);
            s.push_str("0.");
            s.extend(core::iter::repeat_n('0', (-pos) as usize));
            s.push_str(&digits);
        } else {
            s = digits;
            if pos as usize >= count {
                s.extend(core::iter::repeat_n('0', pos as usize - count));
            } else {
                // Significand digits are ASCII so every offset is a boundary.
                s.insert(pos as usize, '.');
            }
        }
        if let Some(marker) = scientific {
            if let Some(p) = precision {
                let existing = count - 1;
                if p > existing {
                    if existing == 0 {
                        s.push('.');
                    }
                    s.extend(core::iter::repeat_n('0', p - existing));
                }
            }
            write!(s, "{marker}{e}")?;
        } else if sci && (!engineering || e != 0) {
            write!(s, "E{e:+}")?;
        }
        Ok(s)
    }

    /// Returns engineering notation, with an exponent divisible by three.
    pub fn to_engineering_string(&self) -> String {
        let mut s = self.render(None, None, true).unwrap_or_default();
        if self.neg {
            s.insert(0, '-');
        }
        s
    }

    /// Expand a positive exponent in fixed-point notation. The zeros are
    /// only text, so do not build and convert the integer they belong to.
    /// Return `None` for other values and beyond the coefficient limit.
    fn expand(&self, precision: usize) -> Option<String> {
        if !self.is_finite()
            || self.is_zero()
            || self.exp <= 0
            || precision >= MAX_PRECISION
            || self.adjusted() >= (MAX_PRECISION - precision) as i64
        {
            return None;
        }
        let mut s = self.coefficient().to_str_radix(10);
        let zeros = self.exp as usize;
        s.reserve_exact(zeros + precision + 1);
        s.extend(core::iter::repeat_n('0', zeros));
        if precision > 0 {
            s.push('.');
            s.extend(core::iter::repeat_n('0', precision));
        }
        Some(s)
    }

    /// Apply Rust sign and width options to a decimal representation.
    fn format(&self, f: &mut fmt::Formatter<'_>, marker: Option<char>) -> fmt::Result {
        let s = match f.precision() {
            Some(p) if marker.is_none() => self.expand(p),
            _ => None,
        };
        let s = match s {
            Some(s) => s,
            None => self.render(marker, f.precision(), false)?,
        };
        f.pad_integral(!self.neg, "", &s)
    }
}

impl fmt::Display for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f, None)
    }
}

impl fmt::LowerExp for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f, Some('e'))
    }
}

impl fmt::UpperExp for Decimal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.format(f, Some('E'))
    }
}

impl Decimal {
    /// Reads a single JSON number or quoted decimal string, preserving every digit.
    /// JSON null maps to None. No intermediate binary floating-point value is used.
    ///
    /// # Errors
    ///
    /// Returns [`ParseError`] for invalid UTF-8, malformed literals or
    /// unsupported JSON values.
    pub fn from_json(input: &[u8]) -> Result<Option<Self>, ParseError> {
        let text = core::str::from_utf8(input)
            .map_err(|_| ParseError)?
            .trim_matches([' ', '\r', '\n', '\t']);
        if text == "null" {
            return Ok(None);
        }
        if let Some(s) = text.strip_prefix('"') {
            let inner = s.strip_suffix('"').ok_or(ParseError)?;
            if !inner.contains('\\') {
                return inner.parse().map(Some);
            }

            // Valid decimal literals are ASCII, so the only possible escapes
            // in a valid quoted value are Unicode escapes for ASCII characters.
            let mut decoded = String::with_capacity(inner.len());
            let mut chars = inner.chars();
            while let Some(ch) = chars.next() {
                if ch != '\\' {
                    decoded.push(ch);
                    continue;
                }
                if chars.next() != Some('u') {
                    return Err(ParseError);
                }
                let mut n = 0;
                for _ in 0..4 {
                    n = n * 16
                        + chars
                            .next()
                            .and_then(|c| c.to_digit(16))
                            .ok_or(ParseError)?;
                }
                if n > 127 {
                    return Err(ParseError);
                }
                decoded.push(n as u8 as char);
            }
            return decoded.parse().map(Some);
        }

        // JSON requires a canonical integer part and digits after a point.
        let unsigned = text.strip_prefix('-').unwrap_or(text);
        let bytes = unsigned.as_bytes();
        if !bytes.first().is_some_and(u8::is_ascii_digit)
            || bytes.first() == Some(&b'0') && bytes.get(1).is_some_and(u8::is_ascii_digit)
            || unsigned
                .find('.')
                .is_some_and(|i| !bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            return Err(ParseError);
        }
        text.parse().map(Some)
    }
}
