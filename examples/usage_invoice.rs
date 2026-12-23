//! Bill one month of metered compute. Run with a file, "-" for stdin, or no arguments for sample data.
mod common;

use std::{cmp::Reverse, collections::BTreeMap, fmt::Write};

use common::Result;
use decimal::{DecimalConvert, Fixed64, Rounding, Scaled128};

type Hours = Fixed64<3>;
const SAMPLE: &str = include_str!("data/usage.txt");

fn main() -> Result<()> {
    common::run(SAMPLE, invoice)
}

fn usage(input: &str) -> Result<BTreeMap<&str, Hours>> {
    let mut events = BTreeMap::new();
    let mut totals = BTreeMap::new();
    for (n, line) in common::rows(input) {
        let mut columns = line.split_whitespace();
        let (Some(id), Some(project), Some(quantity), None) = (
            columns.next(),
            columns.next(),
            columns.next(),
            columns.next(),
        ) else {
            return Err(format!("line {n}: expected event_id project vcpu_hours").into());
        };
        let hours: Hours = quantity.parse().map_err(|e| format!("line {n}: {e}"))?;
        if hours < Hours::ZERO {
            return Err(format!("line {n}: negative usage").into());
        }
        if project == "TOTAL"
            || !project.starts_with(|c: char| c.is_ascii_alphanumeric())
            || !project
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        {
            return Err(format!("line {n}: invalid or reserved project name").into());
        }

        // Compare values, so a retry with 1.50 instead of 1.5 is harmless.
        if let Some(previous) = events.insert(id, (project, hours)) {
            if previous != (project, hours) {
                return Err(format!("line {n}: conflicting event {id}").into());
            }
            continue;
        }
        let sum = totals.entry(project).or_insert(Hours::ZERO);
        *sum = sum
            .checked_add(hours)
            .map_err(|e| format!("line {n}: {e}"))?;
    }
    if totals.is_empty() {
        return Err("no usage events".into());
    }
    Ok(totals)
}

// Each project gets its own first 1,000 hours at the standard rate.
// Aggregate before applying the tiers, even when events arrive out of order.
fn charge(hours: Hours) -> Result<Scaled128> {
    let standard = hours.min("1000".parse()?);
    let excess = hours.checked_sub(standard)?;
    let first = Scaled128::try_from_exact(&standard)?.checked_mul_exact("0.0425".parse()?)?;
    let rest = Scaled128::try_from_exact(&excess)?.checked_mul_exact("0.0340".parse()?)?;
    Ok(first.checked_add(rest)?.rescale_exact(7)?)
}

struct Line<'a> {
    project: &'a str,
    hours: Hours,
    exact: Scaled128,
    billed: Scaled128,
    remainder: Scaled128,
}

fn invoice(input: &str) -> Result<String> {
    let mut lines = Vec::new();
    let mut total_hours = Hours::ZERO;
    let mut total = Scaled128::ZERO;
    let mut posted = Scaled128::ZERO;
    for (project, hours) in usage(input)? {
        let exact = charge(hours)?;
        let billed = exact.rescale(2, Rounding::Floor)?;
        total_hours = total_hours.checked_add(hours)?;
        total = total.checked_add(exact)?;
        posted = posted.checked_add(billed)?;
        lines.push(Line {
            project,
            hours,
            exact,
            billed,
            remainder: exact.checked_sub(billed)?,
        });
    }

    // Round the invoice once. Distribute the missing cents in descending order
    // of fractional cents, breaking ties by project name for reproducible bills.
    let due = total.rescale(2, Rounding::HalfEven)?;
    let cents = due.checked_sub(posted)?.rescale_exact(2)?.raw();
    lines.sort_by_key(|line| (Reverse(line.remainder), line.project));
    for line in lines.iter_mut().take(usize::try_from(cents)?) {
        line.billed = line.billed.checked_add(Scaled128::new(1, 2))?;
    }

    lines.sort_by_key(|line| line.project);
    let mut out = String::from("project\tvcpu_hours\texact_usd\tbilled_usd\n");
    let mut check = Scaled128::ZERO;
    for line in lines {
        check = check.checked_add(line.billed)?;
        writeln!(
            out,
            "{}\t{}\t{:.7}\t{}",
            line.project, line.hours, line.exact, line.billed
        )?;
    }
    if check != due {
        return Err("line items do not reconcile".into());
    }
    writeln!(out, "TOTAL\t{total_hours}\t{total:.7}\t{due}")?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{Result, SAMPLE, invoice, usage};

    #[test]
    fn retries_and_order_do_not_change_the_bill() -> Result<()> {
        let expected = include_str!("data/invoice.tsv");
        assert_eq!(invoice(SAMPLE)?, expected);
        let reversed = SAMPLE.lines().rev().collect::<Vec<_>>().join("\n");
        assert_eq!(invoice(&reversed)?, expected);
        assert_eq!(invoice("1 a 1000\n2 a 1")?, invoice("3 a 1001")?);
        Ok(())
    }

    #[test]
    fn half_even_at_the_invoice_boundary() -> Result<()> {
        // $0.085 rounds down, $0.255 rounds up. Two $0.085 lines owe $0.17.
        assert!(invoice("1 a 2")?.ends_with("\t0.08\n"));
        assert!(invoice("1 a 6")?.ends_with("\t0.26\n"));
        assert!(invoice("1 a 2\n2 b 2")?.ends_with("\t0.17\n"));
        Ok(())
    }

    #[test]
    fn zero_usage_keeps_the_report_scale() -> Result<()> {
        assert!(invoice("1 a 0")?.ends_with("TOTAL\t0.000\t0.0000000\t0.00\n"));
        Ok(())
    }

    #[test]
    fn reject_bad_batches() {
        for input in [
            "",
            "1 a 2\n1 a 3",
            "1 a 2\n1 b 2",
            "1 a -1",
            "1 a 0.0001",
            "1 a 9223372036854775.807\n2 a 0.001",
            "1 TOTAL 5",
            "1 =1+1 5",
            "1 a 1 extra",
        ] {
            assert!(usage(input).is_err(), "{input}");
        }
    }
}
