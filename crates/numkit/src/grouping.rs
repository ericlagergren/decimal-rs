//! Explicit grouping rules for decimal input and display.
//!
//! Apply a Grouping when a field uses separators. The selected convention
//! determines both digit positions and the decimal point, leaving ordinary
//! parsing independent of locale.

#[cfg(feature = "alloc")]
use alloc::string::String;
use core::{
    fmt::{self, Alignment, Write},
    str::FromStr,
};

use crate::{DecimalOperand, literal::Buffer};

/// Separators for the integer digits and the decimal point.
///
/// Use this for text that a person reads or types. It is not a locale
/// database and has no currency symbols.
///
/// ```
/// use numkit::{Fixed64, Grouping};
/// let x: Fixed64<2> = Grouping::COMMA.parse("1,234,567.80")?;
/// assert_eq!(Grouping::PERIOD.display(&x).to_string(), "1.234.567,80");
/// assert_eq!(Grouping::INDIAN.display(&x).to_string(), "12,34,567.80");
/// assert_eq!(format!("{:>10.0}", Grouping::COMMA.display(&x)), " 1,234,568");
/// # Ok::<(), numkit::ConversionError>(())
/// ```
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Grouping {
    /// Printed between groups.
    separator: char,
    /// Replaces the period.
    point: char,
    /// Digits in each group above the lowest three.
    upper: u8,
}

impl Grouping {
    /// `1,234,567.89`
    pub const COMMA: Self = Self::raw(',', '.', 3);
    /// `1.234.567,89`
    pub const PERIOD: Self = Self::raw('.', ',', 3);
    /// `1 234 567,89` with narrow no-break spaces. Input may use
    /// ordinary or no-break spaces.
    pub const SPACE: Self = Self::raw('\u{202f}', ',', 3);
    /// `1’234’567.89`. Input may use the ASCII apostrophe.
    pub const APOSTROPHE: Self = Self::raw('’', '.', 3);
    /// `12,34,567.89`, with lakhs and crores.
    pub const INDIAN: Self = Self::raw(',', '.', 2);

    /// Construct from fields that are known to be distinct.
    const fn raw(separator: char, point: char, upper: u8) -> Self {
        Self {
            separator,
            point,
            upper,
        }
    }

    /// Choose other characters, with three digits in every group. Returns
    /// `None` if they are equal, if either could belong to a number, or if
    /// [`parse`](Self::parse) would read the point as the separator, as with
    /// a narrow space and a space.
    #[must_use]
    pub fn new(separator: char, point: char) -> Option<Self> {
        let reserved = |c: char| c.is_alphanumeric() || matches!(c, '+' | '-');
        let style = Self::raw(separator, point, 3);
        (!style.separates(point) && !reserved(separator) && !reserved(point)).then_some(style)
    }

    /// Format with the digits of [`fmt::Display`]. Width, alignment, fill,
    /// precision and `+` apply to the grouped text. The `0` flag is ignored.
    ///
    /// Only the integer part is grouped. A value that prints with an
    /// exponent needs a precision to print all of its integer digits.
    pub const fn display<T: DecimalOperand + fmt::Display>(self, x: &T) -> Grouped<'_, T> {
        Grouped { style: self, x }
    }

    /// Parse grouped or ungrouped text. Every separator must be in its place,
    /// so `1,23` is an error with [`Self::COMMA`] instead of 123 or 1.23.
    ///
    /// # Errors
    ///
    /// Rejects misplaced separators and anything that [`FromStr`] rejects.
    /// Without the `alloc` feature, the ungrouped text is limited to 104 bytes.
    pub fn parse<T: DecimalOperand + FromStr>(self, s: &str) -> Result<T, T::Err> {
        // No numeric type parses an empty string.
        let invalid = || "".parse();
        if !self.placed(s) {
            return invalid();
        }
        let mut buf = Buffer::default();
        if self.strip(s, &mut buf).is_ok() {
            return buf.text().map_or_else(|_| invalid(), str::parse);
        }
        #[cfg(feature = "alloc")]
        {
            let mut text = String::with_capacity(s.len());
            if self.strip(s, &mut text).is_ok() {
                return text.parse();
            }
        }
        invalid()
    }

    /// Accept the common ways to type the separator.
    const fn separates(self, c: char) -> bool {
        c == self.separator
            || match self.separator {
                '\u{202f}' => matches!(c, ' ' | '\u{a0}'),
                '’' => c == '\'',
                _ => false,
            }
    }

    /// Integer part without the sign.
    fn integer(self, s: &str) -> &str {
        let s = s.strip_prefix(['+', '-']).unwrap_or(s);
        let end = s.find(|c: char| !c.is_ascii_digit() && !self.separates(c));
        end.map_or(s, |end| s.split_at_checked(end).unwrap_or_default().0)
    }

    /// Check group lengths from the right.
    fn placed(self, s: &str) -> bool {
        let mut groups = self.integer(s).rsplit(|c| self.separates(c)).peekable();
        let Some(lowest) = groups.next() else {
            return true;
        };
        if groups.peek().is_none() {
            return true;
        }
        let mut full = lowest.len() == 3;
        while let Some(group) = groups.next() {
            let max = usize::from(self.upper);
            full &= if groups.peek().is_none() {
                (1..=max).contains(&group.len())
            } else {
                group.len() == max
            };
        }
        full
    }

    /// Restore the syntax of [`FromStr`]. Leave a stray separator or point in
    /// the fraction for the parser to reject.
    fn strip(self, s: &str, out: &mut impl Write) -> fmt::Result {
        let integer = self.integer(s);
        let (sign, rest) = s
            .split_once(integer)
            .filter(|_| !integer.is_empty())
            .unwrap_or(("", s));
        out.write_str(sign)?;
        for c in integer.chars().filter(char::is_ascii_digit) {
            out.write_char(c)?;
        }
        let mut chars = rest.chars();
        if rest.starts_with(self.point) {
            chars.next();
            out.write_char('.')?;
        } else if rest.starts_with('.') {
            // The period is not the decimal point of this style.
            return out.write_str("..");
        }
        out.write_str(chars.as_str())
    }
}

/// Grouped text of a decimal, returned by [`Grouping::display`].
#[derive(Clone, Copy, Debug)]
#[must_use]
pub struct Grouped<'a, T> {
    /// Characters and group length.
    style: Grouping,
    /// Number to format.
    x: &'a T,
}

/// Position within the plain text.
#[derive(Clone, Copy, PartialEq)]
enum Part {
    /// Before the first digit.
    Sign,
    /// Digits that can be grouped.
    Integer,
    /// A fraction, exponent or special value.
    Rest,
}

impl Part {
    /// Advance over one character and return its part. Letters ahead of
    /// all digits start a special value, whose diagnostic digits stay together.
    const fn step(&mut self, c: char) -> Self {
        *self = match (*self, c) {
            (Self::Sign, '+' | '-') => Self::Sign,
            (Self::Sign | Self::Integer, '0'..='9') => Self::Integer,
            _ => Self::Rest,
        };
        *self
    }
}

/// First pass, which only measures the text.
struct Measure {
    /// Current position.
    part: Part,
    /// Integer digits seen.
    digits: usize,
    /// Characters seen.
    len: usize,
}

impl Write for Measure {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.chars() {
            self.len += 1;
            self.digits += usize::from(self.part.step(c) == Part::Integer);
        }
        Ok(())
    }
}

/// Second pass, which inserts the separators.
struct Insert<'a, 'b> {
    /// Destination.
    f: &'a mut fmt::Formatter<'b>,
    /// Separators to use.
    style: Grouping,
    /// Current position.
    part: Part,
    /// Integer digits left.
    digits: usize,
}

impl Write for Insert<'_, '_> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for c in s.chars() {
            let part = self.part.step(c);
            self.f.write_char(if part == Part::Rest && c == '.' {
                self.style.point
            } else {
                c
            })?;
            if part == Part::Integer {
                self.digits = self.digits.saturating_sub(1);
                if self.digits >= 3 && (self.digits - 3).is_multiple_of(self.style.upper.into()) {
                    self.f.write_char(self.style.separator)?;
                }
            }
        }
        Ok(())
    }
}

impl<T: fmt::Display> Grouped<'_, T> {
    /// Forward the options that change the digits.
    fn plain(&self, out: &mut impl Write, plus: bool, precision: Option<usize>) -> fmt::Result {
        let x = self.x;
        match (plus, precision) {
            (false, None) => write!(out, "{x}"),
            (true, None) => write!(out, "{x:+}"),
            (false, Some(p)) => write!(out, "{x:.p$}"),
            (true, Some(p)) => write!(out, "{x:+.p$}"),
        }
    }
}

impl<T: fmt::Display> fmt::Display for Grouped<'_, T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (plus, precision) = (f.sign_plus(), f.precision());
        let mut size = Measure {
            part: Part::Sign,
            digits: 0,
            len: 0,
        };
        self.plain(&mut size, plus, precision)?;
        let above = size.digits.saturating_sub(3);
        let len = size.len + above.div_ceil(self.style.upper.into());
        let pad = f.width().unwrap_or(0).saturating_sub(len);
        let left = match f.align() {
            Some(Alignment::Left) => 0,
            Some(Alignment::Center) => pad / 2,
            _ => pad,
        };
        let fill = f.fill();
        for _ in 0..left {
            f.write_char(fill)?;
        }
        let mut out = Insert {
            style: self.style,
            part: Part::Sign,
            digits: size.digits,
            f,
        };
        self.plain(&mut out, plus, precision)?;
        for _ in left..pad {
            f.write_char(fill)?;
        }
        Ok(())
    }
}
