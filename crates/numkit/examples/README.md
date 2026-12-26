# Run the examples

Run these programs from the repository root with the included inputs.
Start with a short calculation or jump to a complete report. The commands
that use `alloc` also work with `std`.

```sh
cargo run --locked --example rounding
cargo run --locked --features alloc --example decimal_context
cargo test --locked --features alloc --examples
```

| Example | Feature | Question |
| --- | --- | --- |
| [rounding](rounding.rs) | Default | How do division and conversion handle a half-cent tie? |
| [split_bill](split_bill.rs) | Default | Who pays the extra cent and how do you reverse the split? |
| [loan](loan.rs) | Default | How does monthly interest rounding affect the last payment? |
| [vwap](vwap.rs) | Default | How do you keep fractional fills exact until reporting an average price? |
| [dotnet](dotnet.rs) | Default | Which four-word .NET values fit exactly in cents? |
| [calibration](calibration.rs) | Default | How can a fused multiply-add recover a small sensor residual? |
| [toolpath](toolpath.rs) | Default | How can one function measure a 3D move in fixed or floating point? |
| [decimal_context](decimal_context.rs) | `alloc` | How do you round a quotient, check the result and trap inexact division? |
| [amount](amount.rs) | `alloc` | How do you calculate tax on a subtotal before storing cents? |
| [json_import](json_import.rs) | `alloc` | How do you reject rounding when importing nullable JSON for `NUMERIC(20, 2)`? |
| [rotation](rotation.rs) | `alloc` | How do you get a 15-degree rotation to 50 places? |

## Reconcile a compute invoice

```sh
cargo run --locked --quiet --example usage_invoice
```

The [sample events](data/usage.txt) cost $64.2276150. Rounding each
project separately collects $64.22. The [invoice](data/invoice.tsv)
charges **$64.23** by rounding the total once with ties to even. It
assigns whole cents first and distributes the remainder by descending
fractional part, breaking ties alphabetically. Both `sandbox` and `staging`
cost $0.085. They receive charges of $0.09 and $0.08 respectively.

[usage_invoice.rs](usage_invoice.rs) takes one billing month for one customer.
Each row has an event ID, project and nonnegative vCPU-hours. Project names
start with an ASCII letter or digit and can also contain dots, underscores
and hyphens. `TOTAL` is reserved. An identical retry counts once per batch.
A repeated ID with different fields fails the batch.

`Fixed64<3>` enforces thousandths of an hour. The first 1,000 hours per
project cost $0.0425 each and additional hours cost $0.0340 each.
`Scaled128::checked_mul_exact` keeps all seven places.

## Measure clock drift

```sh
cargo run --locked --quiet --features alloc --example clock_drift -- - < crates/numkit/examples/data/pulses.txt
```

The [device](data/pulses.txt) starts about 87 microseconds behind and
gains 12.5 microseconds per second. In the [report](data/drift.tsv),
`offset_ns` measures the initial offset, `drift_ppm` the slope and
`rms_ns` the root mean square residual. A positive slope means the device
runs fast. `worst_ns` is the signed residual of greatest magnitude, here
+44.578 ns. `worst_line` points to input line 9, counting comments and
taking the first tie. The fit includes that pulse.

[clock_drift.rs](clock_drift.rs) needs at least three reference/device
timestamp pairs in seconds. Both columns must increase strictly. Use one
continuous run with roughly constant drift. The program reads `Fixed128<9>`,
subtracts the first reference time and fits
`device − reference = offset + slope × elapsed` with equal weights.
`Context::UNLIMITED` keeps the integer nanosecond sums and numerators
exact. Division and square root use 96 significant digits.

For **either** report above, omit arguments for the sample or pass
`-- path/to/file` or `-- -` for standard input. Each program reads one
UTF-8 batch into memory, splits on spaces or tabs and ignores blank lines
and comments beginning with `#`. It validates the batch before writing
tab-separated output with a header.

## Audit Treasury bill auctions

```sh
cargo run --locked --quiet --features alloc --example treasury_bills
```

[treasury_bills.rs](treasury_bills.rs) checks each price per $100 from the
discount rate and days to maturity, then derives the coupon-equivalent yield
from that six-place price. Both published fields must match. The
[2025 sample](data/bills-2025.csv) contains 336 matches, 323 using the
simple formula and 13 using the quadratic formula. An invalid row or
mismatch stops the audit with its line number.

The [Treasury rules](https://www.govinfo.gov/content/pkg/CFR-2025-title31-vol2/pdf/CFR-2025-title31-vol2-part356-appB.pdf)
use 50 working digits in this implementation. Round half up and report
the investment rate as a three-place percentage. Use the simple formula
through 183 days. For the [183-day June auction](https://fiscaldata.treasury.gov/static-data/published-reports/auctions-query/results/R_20250623_2.pdf)
the quadratic formula would give 4.266% instead of 4.267%. February 29
issues use a 365-day basis. The example covers conventions checked on the
2019–2025 exports.

To audit a different year, keep the six quoted fields in this order and
check pagination on the [Fiscal Data export](https://fiscaldata.treasury.gov/datasets/treasury-securities-auctions-data/).
The audit covers only the rows supplied.

```sh
year=2025
api=https://api.fiscaldata.treasury.gov/services/api/fiscal_service/v1/accounting/od/auctions_query
fields=auction_date,issue_date,maturity_date,high_discnt_rate,price_per100,high_investment_rate
filter="security_type:eq:Bill,auction_date:gte:$year-01-01,auction_date:lte:$year-12-31"
curl -fsSL "$api?fields=$fields&filter=$filter&sort=auction_date,maturity_date&format=csv&page%5Bsize%5D=1000" -o bills.csv
cargo run --quiet --features alloc --example treasury_bills -- bills.csv
```

## Close foreign receivables in euros

```sh
cargo run --locked --quiet --example fx_close
```

[fx_close.rs](fx_close.rs) combines a [synthetic ledger](data/receivables.txt)
with [December 2025 ECB rates](data/ecb-dec-2025.csv). The
[report](data/close.tsv) reconciles €9,643.15 received and €14,571.15
open against €24,402.44 originally booked. The €188.14 loss breaks into
€62.59 realized and €125.55 unrealized.

Use one ledger through the close date. Enter each invoice before its
payments. Every payment line counts, including duplicates.

| Event | Space-separated fields after the event name |
| --- | --- |
| `issue` | Date, unique ID, currency, face amount |
| `paid` | Settlement date, invoice ID, foreign amount cleared, actual EUR received |

Foreign amounts allow four places. Cash uses euro cents. Divide by foreign
units per euro and round once to cents, ties to even. Use the last
publication on or before each valuation date, at most four calendar days
old. A missing currency on that date is an error.

This example assumes no prior revaluations. Allocate the original euro
basis to the remaining foreign balance once after all payments. Cash less
the released basis gives realized gain. Closing value less the remaining
basis gives unrealized gain. For other dates and currencies, supply the
[ECB history](https://www.ecb.europa.eu/stats/policy_and_exchange_rates/euro_reference_exchange_rates/html/index.en.html).

```sh
curl -fsSL https://www.ecb.europa.eu/stats/eurofxref/eurofxref-hist.zip -o ecb.zip
unzip -p ecb.zip eurofxref-hist.csv > rates.csv
cargo run --quiet --example fx_close -- rates.csv crates/numkit/examples/data/receivables.txt 2025-12-31
```
