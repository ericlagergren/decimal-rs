//! Revalue foreign receivables in EUR using an ECB historical rates export.
mod feeds;

use std::{
    collections::BTreeMap,
    env,
    error::Error,
    fmt::Write,
    fs,
    io::{self, Write as _},
};

use decimal::{DecimalConvert, Fixed64, Rounding, Scaled128};
use feeds::Date;

type Result<T> = std::result::Result<T, Box<dyn Error>>;
type Cents = Fixed64<2>;
type Amount = Fixed64<4>;
const RATES: &str = include_str!("data/ecb-dec-2025.csv");
const LEDGER: &str = include_str!("data/receivables.txt");

fn main() -> Result<()> {
    let args: Vec<_> = env::args_os().skip(1).collect();
    let output = match args.as_slice() {
        [] => close(RATES, LEDGER, "2025-12-31".parse()?)?,
        [rates, ledger, date] => close(
            &fs::read_to_string(rates)?,
            &fs::read_to_string(ledger)?,
            date.to_str().ok_or("invalid date")?.parse()?,
        )?,
        _ => return Err("usage: fx_close [eurofxref-hist.csv ledger.txt YYYY-MM-DD]".into()),
    };
    io::stdout().lock().write_all(output.as_bytes())?;
    Ok(())
}

struct Rates<'a> {
    columns: BTreeMap<&'a str, usize>,
    days: BTreeMap<Date, Vec<&'a str>>,
}

impl<'a> Rates<'a> {
    // ECB's historical export has an unquoted header and a trailing comma.
    fn read(csv: &'a str) -> Result<Self> {
        let mut lines = csv.lines();
        let mut header = lines
            .next()
            .ok_or("empty rates file")?
            .trim_end_matches(',')
            .split(',');
        if header.next() != Some("Date") {
            return Err("expected ECB Date column".into());
        }
        let mut columns = BTreeMap::new();
        for (i, name) in header.enumerate() {
            if name.len() != 3 || !name.bytes().all(|b| b.is_ascii_uppercase()) {
                return Err("expected a three-letter currency code".into());
            }
            if columns.insert(name, i).is_some() {
                return Err(format!("duplicate currency {name}").into());
            }
        }
        let mut days = BTreeMap::new();
        for row in lines {
            let (date, fields) = row.split_once(',').ok_or("missing currency columns")?;
            let day = date.parse()?;
            let quotes: Vec<_> = fields
                .strip_suffix(',')
                .unwrap_or(fields)
                .split(',')
                .collect();
            if quotes.len() != columns.len() {
                return Err(format!("wrong number of quotes on {date}").into());
            }
            if days.insert(day, quotes).is_some() {
                return Err(format!("duplicate rate date {date}").into());
            }
        }
        Ok(Self { columns, days })
    }

    // Use the most recent publication on or before the requested day.
    // A missing currency on that row must not resurrect a suspended quote.
    fn euros(&self, amount: Amount, ccy: &str, date: Date) -> Result<Cents> {
        let column = self
            .columns
            .get(ccy)
            .ok_or_else(|| format!("unknown currency {ccy}"))?;
        let (as_of, row) = self
            .days
            .range(..=date)
            .next_back()
            .ok_or("no prior publication")?;
        if date.ordinal() - as_of.ordinal() > 4 {
            return Err(format!("stale rate from {as_of} for {date}").into());
        }
        let quote: Fixed64<8> = row
            .get(*column)
            .ok_or("missing rate column")?
            .parse()
            .map_err(|_| format!("unavailable {ccy} on {as_of}"))?;
        if quote <= Fixed64::ZERO {
            return Err("nonpositive exchange rate".into());
        }
        // Rates are foreign units per EUR. Divide directly to cents.
        let euros = Scaled128::try_from_exact(&amount)?.checked_div_to(
            Scaled128::try_from_exact(&quote)?,
            2,
            Rounding::HalfEven,
        )?;
        Ok(Cents::try_from_exact(&euros)?)
    }
}

struct Invoice<'a> {
    issued: Date,
    currency: &'a str,
    face: Amount,
    outstanding: Amount,
    cash: Cents,
}

fn invoices(input: &str, cutoff: Date) -> Result<BTreeMap<&str, Invoice<'_>>> {
    let mut ledger = BTreeMap::new();
    for (i, row) in input.lines().enumerate() {
        if row.trim().is_empty() || row.trim_start().starts_with('#') {
            continue;
        }
        let fields: Vec<_> = row.split_whitespace().collect();
        let &[kind, date, id, a, b] = fields.as_slice() else {
            return Err(format!("line {}: expected five fields", i + 1).into());
        };
        let date: Date = date.parse()?;
        if date > cutoff || id == "TOTAL" || !id.starts_with(|c: char| c.is_ascii_alphanumeric()) {
            return Err(format!("line {}: invalid invoice ID or date after close", i + 1).into());
        }
        match kind {
            "issue" => {
                let face = b.parse()?;
                let invoice = Invoice {
                    issued: date,
                    currency: a,
                    face,
                    outstanding: face,
                    cash: Cents::ZERO,
                };
                if face <= Amount::ZERO || ledger.insert(id, invoice).is_some() {
                    return Err(format!("duplicate or nonpositive invoice {id}").into());
                }
            }
            "paid" => {
                let invoice = ledger
                    .get_mut(id)
                    .ok_or_else(|| format!("unknown invoice {id}"))?;
                let settled: Amount = a.parse()?;
                let cash: Cents = b.parse()?;
                if date < invoice.issued
                    || settled <= Amount::ZERO
                    || settled > invoice.outstanding
                    || cash < Cents::ZERO
                {
                    return Err(format!("invalid payment on {id}").into());
                }
                invoice.outstanding = invoice.outstanding.checked_sub(settled)?;
                invoice.cash = invoice.cash.checked_add(cash)?;
            }
            _ => return Err(format!("unknown event {kind}").into()),
        }
    }
    if ledger.is_empty() {
        return Err("empty ledger".into());
    }
    Ok(ledger)
}

impl Invoice<'_> {
    fn value(&self, rates: &Rates<'_>, cutoff: Date) -> Result<[Cents; 5]> {
        let booked = rates.euros(self.face, self.currency, self.issued)?;
        let open = if self.outstanding == Amount::ZERO {
            Cents::ZERO
        } else {
            rates.euros(self.outstanding, self.currency, cutoff)?
        };

        // Allocate the original cents once, even after multiple payments.
        // The product of two i64 coefficients fits in a Scaled128.
        let remaining = Scaled128::try_from_exact(&booked)?
            .checked_mul_exact(Scaled128::try_from_exact(&self.outstanding)?)?
            .checked_div_to(
                Scaled128::try_from_exact(&self.face)?,
                2,
                Rounding::HalfEven,
            )?;
        let basis = Cents::try_from_exact(&remaining)?;
        let realized = self.cash.checked_sub(booked.checked_sub(basis)?)?;
        let unrealized = open.checked_sub(basis)?;
        Ok([booked, self.cash, open, realized, unrealized])
    }
}

fn close(csv: &str, input: &str, cutoff: Date) -> Result<String> {
    let rates = Rates::read(csv)?;
    let mut out = String::from(
        "invoice\tccy\toutstanding\tbooked_eur\tcash_eur\topen_eur\trealized_eur\tunrealized_eur\n",
    );
    let mut totals = [Cents::ZERO; 5];
    for (id, invoice) in invoices(input, cutoff)? {
        write!(out, "{id}\t{}\t{}", invoice.currency, invoice.outstanding)?;
        for (sum, amount) in totals.iter_mut().zip(invoice.value(&rates, cutoff)?) {
            *sum = sum.checked_add(amount)?;
            write!(out, "\t{amount}")?;
        }
        out.push('\n');
    }
    let [booked, cash, open, realized, unrealized] = totals;
    if cash.checked_add(open)?.checked_sub(booked)? != realized.checked_add(unrealized)? {
        return Err("receivables do not reconcile".into());
    }
    writeln!(
        out,
        "TOTAL\t\t\t{booked}\t{cash}\t{open}\t{realized}\t{unrealized}"
    )?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::{LEDGER, RATES, Result, close};

    #[test]
    fn month_end() -> Result<()> {
        let result = close(RATES, LEDGER, "2025-12-31".parse()?)?;
        assert_eq!(result, include_str!("data/close.tsv"));
        Ok(())
    }

    #[test]
    fn no_lookahead_or_stale_quotes() -> Result<()> {
        let ledger = "issue 2025-12-06 A USD 100";
        let rates = "Date,USD,\n2025-12-08,4,\n2025-12-05,2,";
        let result = close(rates, ledger, "2025-12-08".parse()?)?;
        assert!(result.ends_with("\t50.00\t0.00\t25.00\t0.00\t-25.00\n"));
        assert!(close(rates, ledger, "2025-12-13".parse()?).is_err());
        for invalid in ["N/A", "0", "-1", "NaN", "1,2"] {
            assert!(
                close(
                    &rates.replace(",4,", &format!(",{invalid},")),
                    ledger,
                    "2025-12-08".parse()?
                )
                .is_err()
            );
        }
        Ok(())
    }

    #[test]
    fn split_receipts_preserve_basis_and_final_payment_clears_it() -> Result<()> {
        let rates = "Date,USD\n2025-12-01,3\n2025-12-02,2";
        let cutoff = "2025-12-02".parse()?;
        let one = "issue 2025-12-01 A USD 1\npaid 2025-12-02 A 0.5 0.25";
        let two =
            "issue 2025-12-01 A USD 1\npaid 2025-12-02 A 0.25 0.12\npaid 2025-12-02 A 0.25 0.13";
        let partial = close(rates, one, cutoff)?;
        assert_eq!(partial, close(rates, two, cutoff)?);
        // Half of the original 33 cents is a tie. Leave 16 cents open.
        assert!(partial.ends_with("\t0.33\t0.25\t0.25\t0.08\t0.09\n"));
        let full = format!("{two}\npaid 2025-12-02 A 0.5 0.25");
        assert!(close(rates, &full, cutoff)?.ends_with("\t0.33\t0.50\t0.00\t0.17\t0.00\n"));
        Ok(())
    }

    #[test]
    fn reject_inconsistent_ledger() -> Result<()> {
        let cutoff = "2025-12-31".parse()?;
        for row in [
            "issue 2025-12-31 INV-121 USD 5",
            "paid 2025-12-31 INV-121 10000.01 1",
            "paid 2025-12-01 INV-124 1 1",
            "paid 2025-12-31 INV-121 1 0.001",
            "paid 2026-01-01 INV-121 1 1",
            "paid 2025-12-31 unknown 1 1",
        ] {
            assert!(
                close(RATES, &format!("{LEDGER}\n{row}"), cutoff).is_err(),
                "{row}"
            );
        }
        Ok(())
    }
}
