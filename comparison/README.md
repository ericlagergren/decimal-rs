# Decimal arithmetic comparison

Median nanoseconds per operation on a shared Linux x86-64 host reporting an
AMD EPYC 9V74. Lower is faster. [Raw batch counts and timings](samples.csv)
are from [this arithmetic revision](https://github.com/ericlagergren/decimal-rs/commit/60bf9c748b5dc1f77b40c440a9c7cfc9410fe537).
The last two columns are the variable-scale 96-bit magnitude and signed
fixed-scale types in this crate. A dash means the workload is outside the
selected type's range or precision.

| Input | Op | Decimal | Go | bigdecimal | rust_decimal | DotNetDecimal | Fixed64<5> |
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

The results depend on the operands. Division by a power of two takes a
short path in this crate. The mixed-scale quotient and 100-digit recurring
division are faster in Go. For small amounts, rust_decimal leads arbitrary
precision on addition and multiplication. Fixed64 has a narrower contract,
including a compile-time scale. A single overall speed ratio would hide
these differences.

## Reproduction

Use Rust 1.100.1, Go 1.24.2, Python 3.12 and
[Go decimal at 69eb97f](https://github.com/ericlagergren/decimal/commit/69eb97f2e0c4bc4408edb79263c8df762705f073).
The comparison crate pins rust_decimal 1.43.0 and bigdecimal 0.4.11.
From this directory, run the following, choosing an available CPU.

```sh
GO_DECIMAL_DIR=/path/to/go-decimal GOMAXPROCS=1 taskset -c 2 python3 run.py
```

The script shuffles all 81 combinations once per round with seed 481.
Each process doubles its batch from 32 iterations through the first
batch lasting at least 10 ms. Each cell is the median of nine such batches.
Parsing, process startup and output are outside the clock. Every sampled
batch must return the expected numerical value from Python decimal.
Trailing zeros and status flags are checked separately by conformance tests.
Rust uses borrowed operands and black_box. Go reuses a result receiver,
calls through a method value and stores the returned pointer in a global.
Loop overhead, allocation, differences in API and host load affect the numbers.

| Input | Left operand | Right operand | Context digits |
| --- | --- | --- | ---: |
| mixed | 123.45 | 2.50 | 16 |
| pair | Product of two 256-digit factors | First factor | 780 |
| recurring | 1 | 7 | 100 |
| small | 123.45 | 8 | 16 |
| wide | 12345678901234567890123.45 | 8 | 28 |
| 128d | 128-digit integer | 8 | 134 |
| 1024d | 1,024-digit integer | 8 | 1,030 |

[run.py](run.py) specifies each operand. All results except 1/7 are exact.
The recurring case uses bigdecimal's default 100-digit division precision.
These selected kernels do not predict performance for a distribution of
real applications. No parse, formatting or memory benchmarks were included.
