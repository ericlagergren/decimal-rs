# Reports using public data

Both programs run offline with the supplied files. The download commands below
show how to repeat the checks with the original data sources.

## Audit Treasury bill auctions

[Source](treasury_bills.rs) · [2025 auction data](data/bills-2025.csv)

```sh
cargo run --quiet --features alloc --example treasury_bills
```

For each bill, the program computes the price per $100 from the high discount
rate and the actual days from issue to maturity. It then derives the
coupon-equivalent investment rate from that six-place price. Comparing both
results to the published fields catches errors even when a price difference
would disappear in the yield. A malformed row or mismatch stops the audit
with the input line number and a nonzero exit status.

| Matched in 2025 | Simple yield | Quadratic yield |
| ---: | ---: | ---: |
| 336 | 323 | 13 |

The [U.S. Treasury Fiscal Data auction export](https://fiscaldata.treasury.gov/datasets/treasury-securities-auctions-data/)
is filtered by auction date. The example reads the quoted six-column projection
below, in this order. Repeat for another year by changing `year`. Check the API
page count for larger requests. The audit checks the supplied rows only.

```sh
year=2025
api=https://api.fiscaldata.treasury.gov/services/api/fiscal_service/v1/accounting/od/auctions_query
fields=auction_date,issue_date,maturity_date,high_discnt_rate,price_per100,high_investment_rate
filter="security_type:eq:Bill,auction_date:gte:$year-01-01,auction_date:lte:$year-12-31"
curl -fsSL "$api?fields=$fields&filter=$filter&sort=auction_date,maturity_date&format=csv&page%5Bsize%5D=1000" -o bills.csv
cargo run --quiet --features alloc --example treasury_bills -- bills.csv
```

The formulas follow [31 CFR Part 356, Appendix B, section VI](https://www.govinfo.gov/content/pkg/CFR-2025-title31-vol2/pdf/CFR-2025-title31-vol2-part356-appB.pdf).
The calculation uses 50 significant digits, half-up rounding and a three-place
percentage for the investment rate. It uses the simple formula through 183 days
and the quadratic formula above that. The [June 23, 2025 auction](https://fiscaldata.treasury.gov/static-data/published-reports/auctions-query/results/R_20250623_2.pdf)
illustrates the boundary. Applying the quadratic formula to that 183-day bill
would give 4.266% instead of the published 4.267%. A February 29 issue uses a
365-day basis. These conventions were checked on the 2019–2025 exports.
Other instruments and historical pricing rules are outside the example.

## Close foreign receivables in euros

[Source](fx_close.rs) · [ECB rates](data/ecb-dec-2025.csv) · [Example ledger](data/receivables.txt) · [Expected report](data/close.tsv)

```sh
cargo run --quiet --example fx_close
```

The ledger is synthetic. The rates are an extract of the European Central
Bank's [euro reference rates](https://www.ecb.europa.eu/stats/policy_and_exchange_rates/euro_reference_exchange_rates/html/index.en.html)
for USD, JPY and GBP on every December 2025 publication date. Use the full
history directly to work with other dates and currencies.

```sh
curl -fsSL https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist.zip -o ecb.zip
unzip -p ecb.zip eurofxref-hist.csv > rates.csv
cargo run --quiet --example fx_close -- rates.csv crates/numkit/examples/data/receivables.txt 2025-12-31
```

Supply one whitespace-delimited ledger through the close date. An invoice
must appear before its payments. Include each payment once. Repeated payment rows count as separate receipts.

| Event | Date | Invoice ID | Fourth field | Fifth field |
| --- | --- | --- | --- | --- |
| `issue` | Issue date | Unique ID | Foreign currency code | Face amount |
| `paid` | Settlement date | Existing ID | Foreign amount cleared | Actual EUR received |

Foreign amounts can have up to four fractional places. Cash is in euro cents.
The example divides foreign amounts by foreign units per euro, rounding
directly to cents with ties to even. It uses the last ECB publication on or
before each valuation date, with a four-calendar-day freshness limit. A
missing quote on that publication is an error. Receipts come from the ledger
because reference rates do not tell you how much cash arrived.

For each invoice, allocate the original euro book value in proportion to
the remaining foreign balance, rounding once after all payments. The amount
released is the original value less that remaining basis. Realized gain is
cash less released basis. Unrealized gain is the closing valuation less the
remaining basis. The report covers each invoice since issue and assumes no
earlier revaluation entries. This is an illustrative valuation policy.

The sample reconciles €9,643.15 received plus €14,571.15 still open against
€24,402.44 originally booked. The €188.14 difference consists of a €62.59
realized loss and a €125.55 unrealized loss.

# Other batch reports

Run either of the following programs from the repository root with no arguments for a sample,
a file path for your own data, or `-` for standard input. Both read a single
UTF-8 batch into memory. Separate fields with spaces or tabs. Blank lines and
lines beginning with `#` are ignored. A bad batch exits with an error before
writing any report. Output is tab-separated and includes a header.

## Reconcile a compute invoice

[Source](usage_invoice.rs) · [Sample events](data/usage.txt) · [Expected invoice](data/invoice.tsv)

```sh
cargo run --quiet --example usage_invoice -- crates/numkit/examples/data/usage.txt
```

Each row contains an event ID, project name and nonnegative vCPU-hours.
Use one customer and one billing month per file. Project names start with
an ASCII letter or digit and may also contain dots, underscores and hyphens.
`TOTAL` is reserved. The same ID can be retried with the same project and
quantity. Conflicting retries fail the batch. Deduplication covers one batch.

The example plan charges each project $0.0425 per hour up to 1,000 hours and
$0.0340 per hour thereafter. `Fixed64<3>` rejects quantities that would lose
precision at a thousandth of an hour. Multiplying those hours by four-place
rates with `Scaled128::checked_mul_exact` preserves all seven fractional places.

The sample's exact total is $64.2276150. Rounding each project independently
to the nearest cent with ties to even would collect $64.22. The invoice rounds
the total once to **$64.23**. It starts each project at whole cents rounded
down and awards the remaining cents to the largest fractional remainders.
The two projects tied at $0.085 each illustrate the tie-break. Alphabetical
order gives `sandbox` $0.09 and `staging` $0.08. Input order has no effect.

## Measure clock drift

[Source](clock_drift.rs) · [Sample pulses](data/pulses.txt) · [Expected report](data/drift.tsv)

```sh
cargo run --quiet --features alloc --example clock_drift -- - < crates/numkit/examples/data/pulses.txt
```

Each row contains the reference timestamp and the device timestamp for the
same pulse, in seconds with nanosecond resolution. Provide at least three
pairs with both clocks strictly increasing. Use a single uninterrupted run
with approximately constant drift. The fit gives each pulse equal weight.

The program fits `device − reference = offset + slope × elapsed` by least
squares. It parses seconds as `Fixed128<9>` and works in integer nanoseconds
relative to the first reference timestamp. `Context::UNLIMITED` keeps the
sums, coefficient numerators and residual numerators exact. The report uses
96 significant digits for division and square root before rounding for display.

The sample device starts about 87 microseconds behind and gains about
12.5 microseconds per second. Its largest deviation from the fitted line
is +44.578 ns on input line 9.

| Column | Meaning |
| --- | --- |
| `offset_ns` | Fitted device time minus reference time at the first pulse, in nanoseconds |
| `drift_ppm` | Rate difference in parts per million. Positive means the device runs fast. |
| `rms_ns` | Square root of the mean squared residual across all pulses, in nanoseconds |
| `worst_ns` | Signed residual with the greatest absolute value, in nanoseconds |
| `worst_line` | Original one-based line number, including comments. The first tie wins. |

A large residual can help locate a mismatched pulse. The fit includes every
pair, so inspect the indicated row before drawing conclusions about the clock.
