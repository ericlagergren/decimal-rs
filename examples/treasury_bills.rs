//! Audit Treasury bill prices and coupon-equivalent yields against Fiscal Data CSV.
mod common;
mod feeds;

use common::Result;
use decimal::{Context, Decimal, Fixed64, Rounding, Status};
use feeds::{Date, leap};

const SAMPLE: &str = include_str!("data/bills-2025.csv");
const HEADER: &str = r#""auction_date","issue_date","maturity_date","high_discnt_rate","price_per100","high_investment_rate""#;

fn main() -> Result<()> {
    common::run(SAMPLE, audit)
}

// Use 366 for March 1 before a leap year through February 28 of that
// leap year. The issue day itself is excluded, including February 29.
fn year_days(issue: Date) -> i32 {
    let year = issue.year + i32::from((issue.month, issue.day) >= (2, 29));
    365 + i32::from(leap(year))
}

fn quote(days: i32, year: i32, discount_pct: Fixed64<6>) -> Result<(Decimal, Decimal)> {
    let mut cx = Context::new(50)?.with_rounding(Rounding::HalfUp);
    cx.traps = !(Status::INEXACT | Status::ROUNDED);
    let par = Decimal::from(100);
    let term = Decimal::from(days);

    // With discount expressed in percentage points, P = 100 - d*r/360.
    // The published six-place price is the input to the yield calculation.
    let discount = cx.mul(&discount_pct, &term);
    let reduction = cx.div(&discount, &Decimal::from(360));
    let price = cx.sub(&par, &reduction);
    let price = cx.quantize(&price, 6);
    cx.check()?;
    if price <= Decimal::ZERO {
        return Err("nonpositive price".into());
    }

    // Appendix B, part VI. Let t = days/year and g = (100 - P)/P.
    let t = cx.div(&term, &Decimal::from(year));
    let gain = cx.sub(&par, &price);
    let g = cx.div(&gain, &price);
    let yield_rate = if days <= 183 {
        cx.div(&g, &t)
    } else {
        // Solve (2t - 1)i²/4 + t*i - g = 0. Rationalize the positive
        // root to avoid subtracting nearly equal numbers at small rates.
        let two = Decimal::from(2);
        let factor = cx.fma(&two, &t, &Decimal::from(-1));
        let square = cx.mul(&t, &t);
        let discriminant = cx.fma(&factor, &g, &square);
        let root = cx.sqrt(&discriminant);
        let denominator = cx.add(&t, &root);
        let numerator = cx.mul(&two, &g);
        cx.div(&numerator, &denominator)
    };
    let percent = cx.mul(&yield_rate, &par);
    let investment = cx.quantize(&percent, 3);
    cx.check()?;
    Ok((price, investment))
}

// The selected API fields are quoted ISO dates and numbers. Reject other
// column layouts instead of trying to implement a general CSV reader.
fn check_row(row: &str) -> Result<i32> {
    let fields = row
        .strip_prefix('"')
        .and_then(|r| r.strip_suffix('"'))
        .ok_or("expected quoted CSV fields")?;
    let fields: Vec<_> = fields.split("\",\"").collect();
    let &[auction, issue, maturity, discount, price, investment] = fields.as_slice() else {
        return Err("expected six columns".into());
    };
    let auction: Date = auction.parse()?;
    let issue: Date = issue.parse()?;
    let maturity: Date = maturity.parse()?;
    let days = maturity.ordinal() - issue.ordinal();
    if auction > issue || !(1..=366).contains(&days) {
        return Err("invalid auction, issue or maturity dates".into());
    }
    let (p, i) = quote(days, year_days(issue), discount.parse()?)?;
    let published_price: Fixed64<6> = price.parse()?;
    let published_rate: Fixed64<6> = investment.parse()?;
    if p != Decimal::from(published_price) || i != Decimal::from(published_rate) {
        return Err(format!(
            "auction {auction}, maturity {maturity}: calculated {p} and {i}%, published {price} and {investment}%"
        ).into());
    }
    Ok(days)
}

fn audit(input: &str) -> Result<String> {
    let mut rows = common::rows(input);
    if rows.next().map(|(_, s)| s) != Some(HEADER) {
        return Err("expected the six-column Treasury bill export (see examples/README.md)".into());
    }
    let (mut checked, mut long) = (0usize, 0usize);
    for (line, row) in rows {
        let days = check_row(row).map_err(|e| format!("line {line}: {e}"))?;
        checked += 1;
        long += usize::from(days > 183);
    }
    if checked == 0 {
        return Err("no auctions".into());
    }
    Ok(format!(
        "matched\tsimple_yield\tquadratic_yield\n{checked}\t{}\t{long}\n",
        checked - long
    ))
}

#[cfg(test)]
mod tests {
    use super::{HEADER, Result, SAMPLE, audit, check_row};

    #[test]
    fn all_2025_auctions() -> Result<()> {
        assert_eq!(
            audit(SAMPLE)?,
            "matched\tsimple_yield\tquadratic_yield\n336\t323\t13\n"
        );
        Ok(())
    }

    #[test]
    fn leap_year_and_holiday_boundaries() -> Result<()> {
        for row in [
            r#""2023-02-27","2023-03-02","2023-06-01","4.750000","98.799306","4.888000""#,
            r#""2024-02-26","2024-02-29","2024-05-30","5.255000","98.671653","5.400000""#,
            r#""2025-06-23","2025-06-26","2025-12-26","4.120000","97.905667","4.267000""#,
        ] {
            check_row(row)?;
        }
        Ok(())
    }

    #[test]
    fn rejects_incomplete_or_changed_results() {
        assert!(audit(HEADER).is_err());
        assert!(audit(&SAMPLE.replacen("99.668278", "99.668279", 1)).is_err());
        assert!(audit(&SAMPLE.replacen("4.339000", "4.338000", 1)).is_err());
        assert!(audit(&SAMPLE.replacen("4.265000", "null", 1)).is_err());
    }
}
