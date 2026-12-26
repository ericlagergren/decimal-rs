# Benchmark guide

Choose a report by what you need to compare. These are measurements of
particular revisions, operands and machines. Each report states which
work is inside the timer and which way to read its ratios.

| Question | Report |
| --- | --- |
| How do the two wire encodings compare? | [BID and DPD](interchange.md), [mixed operands](mixed.md), [BID32 follow-up](bid32/README.md) |
| What changed across implementations? | [Fixed-width kernels](fixed.md), [trait refactor](traits.md), [elementary functions](elementary.md) |
| What does a different library do on the same data? | [Rust decimal crates](rivals/README.md), [rational libraries](rational/README.md), [Rust and Go](#rust-and-go-arithmetic) |
| Where do allocations occur? | [Reusable results](../../tools/destination/README.md), [downstream probes](../../tools/kernels/README.md) |

## Rust and Go arithmetic

The [recorded samples](samples.csv) come from [60bf9c7](https://github.com/ericlagergren/numkit/commit/60bf9c748b5dc1f77b40c440a9c7cfc9410fe537)
on a shared AMD EPYC 9V74 Linux x86-64 host. Each cell reports median
nanoseconds per operation. A dash means the type lacked the range or
precision for that workload.

| Input | Op | Decimal | Go | bigdecimal | rust_decimal | DotNetDecimal | `Fixed64<5>` |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| mixed | add | 32.15 | 50.69 | 59.05 | 10.16 | 14.51 | 0.97 |
| mixed | mul | 19.80 | 37.98 | 41.96 | 9.56 | 11.94 | 5.48 |
| mixed | div | 66.45 | 45.09 | 156.92 | 43.47 | 50.54 | 4.32 |
| pair | add | 45.13 | 79.07 | 64.61 | — | — | — |
| pair | mul | 441.95 | 309.32 | 438.53 | — | — | — |
| pair | div | 594.70 | 21749.54 | 621.68 | — | — | — |
| recurring | div | 1367.92 | 356.35 | 5675.64 | — | — | — |
| small | add | 45.55 | 49.50 | 79.12 | 10.01 | 15.92 | 1.11 |
| small | mul | 20.06 | 33.91 | 69.90 | 10.36 | 11.61 | 5.08 |
| small | div | 33.12 | 44.54 | 241.64 | 42.37 | 14.72 | 4.49 |
| wide | add | 43.87 | 56.15 | 99.62 | 12.13 | 16.04 | — |
| wide | mul | 20.20 | 44.84 | 74.09 | 10.06 | 11.76 | — |
| wide | div | 38.75 | 163.18 | 264.66 | 29.10 | 14.97 | — |
| 128d | add | 34.40 | 58.81 | 56.61 | — | — | — |
| 128d | mul | 51.32 | 50.65 | 62.02 | — | — | — |
| 128d | div | 50.36 | 322.04 | 92.91 | — | — | — |
| 1024d | add | 38.59 | 117.95 | 61.68 | — | — | — |
| 1024d | mul | 72.34 | 92.54 | 73.25 | — | — | — |
| 1024d | div | 67.69 | 1356.86 | 365.65 | — | — | — |

The divisor matters. Dividing by eight takes a short path in numkit.
Go led the mixed-scale and recurring divisions in this sample. Small
fixed-scale operations have a narrower contract than arbitrary precision.
Choose rows that match the application before comparing medians.

## Reproduce the run

From `crates/comparison/`, use Rust 1.100.1, Python 3.12, Go 1.24.2 and
[Go decimal at 69eb97f](https://github.com/ericlagergren/decimal/commit/69eb97f2e0c4bc4408edb79263c8df762705f073).
[The manifest](Cargo.toml) pins rust_decimal 1.43.0 and bigdecimal 0.4.11.
Choose an available CPU. [run.py](run.py) replaces `samples.csv`, so
preserve any previous run you need.

```sh
GO_DECIMAL_DIR=/path/to/go-decimal GOMAXPROCS=1 taskset -c 2 python3 run.py
```

| Input | Left operand | Right operand | Context digits |
| --- | --- | --- | ---: |
| mixed | 123.45 | 2.50 | 16 |
| pair | Product of two 256-digit factors | First factor | 780 |
| recurring | 1 | 7 | 100 |
| small | 123.45 | 8 | 16 |
| wide | 12345678901234567890123.45 | 8 | 28 |
| 128d | 128-digit integer | 8 | 134 |
| 1024d | 1,024-digit integer | 8 | 1,030 |

Only 1/7 requires rounding. It uses bigdecimal's default 100 digits.
The driver shuffles 81 combinations per round with seed 481. Each process
starts at 32 iterations and doubles to a batch lasting at least 10 ms.
Medians use nine final batches. Python decimal checks every sampled value.
See [verification](../../VERIFICATION.md) for flags and trailing zeros.

Rust borrows inputs through `black_box`. Go calls a method value, reuses
a receiver and saves the returned pointer globally. The timing includes
loop and allocation costs. Parsing, startup and printing happen outside
the loop. This run collects no memory measurements.
