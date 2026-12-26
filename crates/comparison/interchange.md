# BID and DPD on equal inputs

Both types unpack their own coefficient encoding, run the same arithmetic
and pack the result in the original encoding. In this run, short decimal64
addition took 24.5 ns with BID and 26.6 ns with DPD. For decimal128 the
same operation took 29.8 and 52.2 ns. decimal32 addition favored DPD.
For full-precision decimal128 multiplication the medians were within 2%.

## Method

The [benchmark](../numkit/benches/interchange.rs) parses each input in both
representations and checks canonical result words before timing. Timings
include operand and result barriers. Parsing, equality checks and explicit
transcoding are outside the loop. Each measurement doubles the iteration
count from 128 until a batch takes at least 3 ms. The [raw data](interchange.csv)
records counts and elapsed nanoseconds for that final batch.

The table gives median ns/op over 16 paired rounds, alternating which
encoding runs first. Each ratio divides the DPD median by the BID median.
Values above 1 mean BID took less time. The short inputs are 123.45 and
2.50. Full inputs start with 9.876543 and 1.234567 and fill the precision
of each format. FMA computes x × y + x. Unary operations use x.
Generic square root calls `DecimalRoots::try_sqrt`.

Rust 1.100.1, release profile, default features, Linux x86-64, AMD EPYC
9V74, one pinned virtual CPU on a shared host. CPU scheduling can affect
individual samples. These fixtures do not characterize arbitrary workloads,
and small differences may be noise.

```sh
taskset -c 2 cargo bench --locked --bench interchange > interchange.csv
```

| Inputs | Operation | BID32 | DPD32 | Ratio | BID64 | DPD64 | Ratio | BID128 | DPD128 | Ratio |
|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| short | add | 24.0 | 20.5 | 0.85× | 24.5 | 26.6 | 1.09× | 29.8 | 52.2 | 1.75× |
| short | mul | 21.1 | 16.8 | 0.80× | 20.3 | 24.1 | 1.19× | 29.8 | 48.0 | 1.61× |
| short | div | 43.9 | 40.0 | 0.91× | 59.6 | 67.2 | 1.13× | 285.7 | 287.4 | 1.01× |
| short | rem | 97.8 | 89.2 | 0.91× | 71.3 | 73.5 | 1.03× | 74.2 | 91.3 | 1.23× |
| short | fma | 134.3 | 126.9 | 0.94× | 146.0 | 156.9 | 1.07× | 138.5 | 158.1 | 1.14× |
| short | sqrt | 47.2 | 52.6 | 1.11× | 48.9 | 64.9 | 1.33× | 597.1 | 604.8 | 1.01× |
| short | generic_sqrt | 48.6 | 49.7 | 1.02× | 50.7 | 62.8 | 1.24× | 665.9 | 650.9 | 0.98× |
| short | sin | 16985.0 | 17298.7 | 1.02× | 16707.2 | 16519.0 | 0.99× | 19700.8 | 20260.2 | 1.03× |
| full | add | 56.0 | 50.2 | 0.90× | 49.5 | 50.7 | 1.02× | 56.9 | 75.3 | 1.32× |
| full | mul | 51.8 | 49.2 | 0.95× | 55.4 | 59.8 | 1.08× | 317.2 | 320.5 | 1.01× |
| full | div | 49.7 | 46.1 | 0.93× | 48.0 | 48.9 | 1.02× | 137.3 | 151.0 | 1.10× |
| full | rem | 74.2 | 71.0 | 0.96× | 73.6 | 82.3 | 1.12× | 84.8 | 100.5 | 1.19× |
| full | fma | 142.7 | 133.2 | 0.93× | 154.4 | 153.9 | 1.00× | 549.5 | 552.4 | 1.01× |
| full | sqrt | 42.6 | 39.1 | 0.92× | 63.3 | 78.3 | 1.24× | 433.8 | 452.1 | 1.04× |
| full | generic_sqrt | 36.9 | 37.5 | 1.02× | 67.8 | 77.5 | 1.14× | 447.3 | 473.5 | 1.06× |
| full | sin | 15151.2 | 14930.6 | 0.99× | 16581.0 | 15972.3 | 0.96× | 15025.1 | 14914.1 | 0.99× |
