# Batch reports

Run either program from the repository root with no arguments for a sample,
a file path for your own data, or `-` for standard input. Both read a single
UTF-8 batch into memory. Separate fields with spaces or tabs. Blank lines and
lines beginning with `#` are ignored. A bad batch exits with an error before
writing any report. Output is tab-separated and includes a header.

## Reconcile a compute invoice

[Source](usage_invoice.rs) · [Sample events](data/usage.txt) · [Expected invoice](data/invoice.tsv)

```sh
cargo run --quiet --example usage_invoice -- examples/data/usage.txt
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
cargo run --quiet --features alloc --example clock_drift -- - < examples/data/pulses.txt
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
