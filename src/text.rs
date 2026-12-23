//! Decimal literals, formatting and string serialization.

use alloc::{
    string::{String, ToString},
    vec::Vec,
};
use core::{
    fmt::{self, Write},
    str::FromStr,
};

use crate::{BigUint, Context, Decimal, Kind, MAX_EXPONENT, MAX_PRECISION, Small};

/// A malformed literal or an unsupported exponent.
#[derive(Copy, Clone, Debug, Eq, PartialEq)]
pub struct ParseError;

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("invalid decimal literal")
    }
}

impl core::error::Error for ParseError {}

impl FromStr for Decimal {
    type Err = ParseError;

    fn from_str(s: &str) -> Result<Self, ParseError> {
        let neg = s.starts_with('-');
        let s = s.strip_prefix(['+', '-']).unwrap_or(s);
        if s.eq_ignore_ascii_case("inf") || s.eq_ignore_ascii_case("infinity") {
            return Ok(Self::INFINITY.with_sign(neg));
        }
        let (kind, s) = if s.get(..4).is_some_and(|t| t.eq_ignore_ascii_case("snan")) {
            (Kind::Signaling, &s[4..])
        } else if s.get(..3).is_some_and(|t| t.eq_ignore_ascii_case("nan")) {
            (Kind::Quiet, &s[3..])
        } else {
            (Kind::Finite, s)
        };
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
                    exponent = s[i + 1..].parse().map_err(|_| ParseError)?;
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
        if exp.unsigned_abs() > (MAX_EXPONENT + MAX_PRECISION as i64) as u64 {
            return Err(ParseError);
        }
        let coeff = if let Some(n) = value {
            Small(n)
        } else {
            let digits = s
                .as_bytes()
                .iter()
                .copied()
                .take_while(|c| !matches!(c, b'e' | b'E'))
                .filter(u8::is_ascii_digit)
                .collect::<Vec<_>>();
            BigUint::parse_bytes(&digits, 10).ok_or(ParseError)?.into()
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
                write!(s, "{}", self.coefficient())?;
            }
            return Ok(s);
        }
        let mut x = self.abs();
        if let Some(p) = precision {
            if p >= MAX_PRECISION {
                return Err(fmt::Error);
            }
            if scientific.is_some() {
                // Literals can carry exponents outside an arithmetic
                // context. Round only the significand, then restore the
                // original exponent plus any carry from rounding.
                let exp = x.exp;
                x.exp = 0;
                x = Context::new(p + 1).map_err(|_| fmt::Error)?.round(&x);
                x.exp += exp;
            } else {
                let mut c = Context::UNLIMITED;
                c.exact = false;
                x = c.quantize(&x, p as i64);
                if !x.is_finite() {
                    // A fixed-point expansion would exceed the coefficient limit.
                    return self.render(None, None, false);
                }
            }
        }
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
        if pos <= 0 {
            s.push_str("0.");
            s.extend(core::iter::repeat_n('0', (-pos) as usize));
            s.push_str(&digits);
        } else if pos as usize >= digits.len() {
            s.push_str(&digits);
            s.extend(core::iter::repeat_n('0', pos as usize - digits.len()));
        } else {
            let (a, b) = digits.split_at(pos as usize);
            s.push_str(a);
            s.push('.');
            s.push_str(b);
        }
        if let Some(marker) = scientific {
            if let Some(p) = precision {
                let existing = digits.len() - 1;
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

    /// Format a fixed-point number using its scale as the default precision.
    pub(crate) fn format_fixed(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let places = f.precision().unwrap_or(self.scale() as usize);
        let s = self.render(None, Some(places), false)?;
        f.pad_integral(!self.neg, "", &s)
    }

    /// Apply Rust sign and width options to a decimal representation.
    fn format(&self, f: &mut fmt::Formatter<'_>, marker: Option<char>) -> fmt::Result {
        let s = self.render(marker, f.precision(), false)?;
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

#[cfg(feature = "serde")]
impl serde::Serialize for Decimal {
    fn serialize<T: serde::Serializer>(&self, s: T) -> Result<T::Ok, T::Error> {
        s.collect_str(self)
    }
}

#[cfg(feature = "serde")]
impl<'de> serde::Deserialize<'de> for Decimal {
    fn deserialize<T: serde::Deserializer<'de>>(d: T) -> Result<Self, T::Error> {
        let s = <String as serde::Deserialize>::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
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
            || bytes[0] == b'0' && bytes.get(1).is_some_and(u8::is_ascii_digit)
            || unsigned
                .find('.')
                .is_some_and(|i| !bytes.get(i + 1).is_some_and(u8::is_ascii_digit))
        {
            return Err(ParseError);
        }
        text.parse().map(Some)
    }
}
