//! Gregorian dates shared by the Treasury and ECB feed readers.
use std::{fmt, str::FromStr};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Date {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

pub fn leap(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days(year: i32, month: u8) -> u8 {
    match month {
        2 => 28 + u8::from(leap(year)),
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    }
}

impl Date {
    pub fn ordinal(self) -> i32 {
        let y = self.year - 1;
        let before = 365 * y + y / 4 - y / 100 + y / 400;
        let months: i32 = (1..self.month).map(|m| i32::from(days(self.year, m))).sum();
        before + months + i32::from(self.day)
    }
}

impl FromStr for Date {
    type Err = &'static str;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let invalid = "expected a valid YYYY-MM-DD date";
        let mut parts = s.split('-');
        let mut number = |width| {
            let field = parts.next().ok_or(invalid)?;
            if field.len() != width || !field.bytes().all(|b| b.is_ascii_digit()) {
                return Err(invalid);
            }
            Ok(field)
        };
        let year = number(4)?.parse().map_err(|_| invalid)?;
        let month = number(2)?.parse().map_err(|_| invalid)?;
        let day = number(2)?.parse().map_err(|_| invalid)?;
        if parts.next().is_some() || year == 0 || !(1..=days(year, month)).contains(&day) {
            return Err(invalid);
        }
        Ok(Self { year, month, day })
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

#[cfg(test)]
mod tests {
    use super::Date;

    #[test]
    fn gregorian_dates() -> Result<(), &'static str> {
        assert!("1900-02-29".parse::<Date>().is_err());
        assert!("2025-04-31".parse::<Date>().is_err());
        assert!("2025-1-02".parse::<Date>().is_err());
        let start: Date = "1999-12-31".parse()?;
        let end: Date = "2000-03-01".parse()?;
        assert_eq!(end.ordinal() - start.ordinal(), 61);
        Ok(())
    }
}
