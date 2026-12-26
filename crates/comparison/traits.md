# Cost of the decimal API refactor

The [paired timings](traits.csv) cover 36 fixed-width cases and 198
interchange cases. Each row gives the before and after medians in ns/op,
the ratio of the unrounded medians (after divided by before), and both
interquartile ranges. Smaller ratios are better. These are repeated
measurements of the individual inputs in the benchmarks. They do not
estimate the distribution of operands in an application.

## Method

Compare [50a97db](https://github.com/ericlagergren/numkit/commit/50a97dbce97aaaeedef6de0ea3ad1642bb47c925)
with the refactored kernels. Both builds used Rust 1.100.1, the release
profile, and the default features on the same Linux x86-64 virtual host
(AMD EPYC 9V74). The baseline binaries were retained across the refactor.
The revised binaries include the native remainder and addition overflow
paths. The baseline includes Fixed256 and the latest coefficient and
packing paths at the time of measurement. Subsequent corrections to
exp2, exp_m1, ln_1p and hyperbolic functions are outside these timings.

Build the two executables in each checkout. Use the executable paths in
Cargo's compiler-artifact messages and keep the binaries separate.

```sh
cargo build --release --locked --bench fixed --message-format=json-render-diagnostics
cargo build --release --locked --bench interchange --message-format=json-render-diagnostics
```

Run each executable with `taskset -c 6`, alternating which build runs
first on successive pairs. Input parsing and output formatting are outside
the timed loops. Both benchmarks use `black_box`.

- [fixed](../numkit/benches/fixed.rs) ran 12 pairs of processes. Each timing
  doubles the batch size from 32 calls until a batch takes at least 8 ms.
  The printed results agreed after accounting for the BID type rename.
- [interchange](../numkit/benches/interchange.rs) ran two pairs of processes.
  Each process alternates BID and DPD order over 16 rounds, giving 32
  samples per build, case and encoding. Batches start at 128 calls and
  double up to a minimum duration of 3 ms. Equivalent inputs and results
  are compared as BID words before timing.
- Divide elapsed nanoseconds by the number of iterations in each final
  batch. Take the median of those samples and use Python's
  `statistics.quantiles` with the exclusive method for the quartiles.
  All samples are included. Samples from one process can be correlated,
  and the virtual CPU is shared. The quartiles describe variation across
  batches, not confidence intervals.

## Fixed-width results

| Operation | Before ns | After ns | Ratio |
|---|---:|---:|---:|
| d32 add | 18.32 | 19.14 | 1.04 |
| d64 add | 18.15 | 16.72 | 0.92 |
| d64 generic add | 25.76 | 22.77 | 0.88 |
| d64 mul | 15.62 | 14.49 | 0.93 |
| d64 div | 69.52 | 56.46 | 0.81 |
| d64 overflow | 65.45 | 24.00 | 0.37 |
| d64 sqrt | 58.31 | 53.56 | 0.92 |
| d64 generic sqrt | 62.36 | 53.79 | 0.86 |
| d64 sin | 24032.16 | 19219.20 | 0.80 |
| d128 add | 162.12 | 159.36 | 0.98 |
| d128 generic add | 188.16 | 163.01 | 0.87 |
| d128 sqrt | 549.66 | 496.03 | 0.90 |
| d128 fma | 227.25 | 172.93 | 0.76 |
| DotNetDecimal add | 204.01 | 153.31 | 0.75 |
| Scaled96 add | 164.59 | 127.12 | 0.77 |
| Scaled96 mul | 55.04 | 54.82 | 1.00 |
| Scaled96 div | 172.34 | 165.24 | 0.96 |
| Scaled96 fma | 148.34 | 135.23 | 0.91 |
| Scaled128 add | 148.41 | 133.13 | 0.90 |
| Scaled128 mul | 57.47 | 56.35 | 0.98 |
| Scaled128 div | 189.68 | 217.03 | 1.14 |
| Scaled128 fma | 131.20 | 164.11 | 1.25 |
| Fixed256 add | 3.86 | 3.52 | 0.91 |
| Fixed256 mul | 170.34 | 158.05 | 0.93 |
| Fixed256 div | 854.44 | 767.69 | 0.90 |
| Fixed256 sqrt | 1638.68 | 1585.59 | 0.97 |
| Fixed256 fma | 146.08 | 162.51 | 1.11 |
| Fixed32 add | 1.37 | 1.30 | 0.95 |
| Fixed32 mul | 4.08 | 4.29 | 1.05 |
| Fixed32 div | 2.71 | 2.32 | 0.86 |
| Fixed64 add | 1.28 | 1.08 | 0.85 |
| Fixed64 negative mul | 33.60 | 28.57 | 0.85 |
| Fixed64 negative div | 1187.90 | 1014.61 | 0.85 |
| Fixed96 div | 47.60 | 38.47 | 0.81 |
| Fixed128 mul | 86.95 | 76.40 | 0.88 |
| Fixed128 sqrt | 1163.13 | 1139.91 | 0.98 |

Generic calls use static dispatch. The timings include the entire
operation and the cost of returning a checked result. The d64 overflow
case now detects a carry at the highest quantum and selects the signed
infinity or finite limit directly. Scaled128 division and fused multiply-add,
and Fixed256 fused multiply-add, all had higher medians on this run.
The host was shared with other work, including builds on the same VM.
The timings cannot establish that the trait changes caused these differences.

## Remainder

When both aligned coefficients fit in a `u128`, remainder can check the
quotient and compute the residual with native integers. Larger gaps
still go through the bounded multiword path.

| Inputs | Width | BID before ns | BID after ns | DPD before ns | DPD after ns |
|---|---:|---:|---:|---:|---:|
| short | 32 | 85.12 | 30.53 | 90.32 | 33.08 |
| full | 32 | 86.35 | 32.09 | 91.77 | 36.79 |
| short | 64 | 60.47 | 27.24 | 73.82 | 37.91 |
| full | 64 | 87.41 | 30.02 | 91.17 | 41.77 |
| short | 128 | 91.87 | 76.92 | 129.98 | 182.41 |
| full | 128 | 107.41 | 28.60 | 145.83 | 73.37 |

## Earlier measurements

The [initial run](traits-initial.csv) and [overflow rerun](traits-overflow.csv)
used [4815f2e](https://github.com/ericlagergren/numkit/commit/4815f2ebae169152b4d32905c117ab4844e532c9)
as the baseline, before the concurrent work on signed scales, Fixed256,
wide arithmetic and DPD packing merged. Both used CPU 2, 20 process pairs
for fixed and four for interchange. The first run exposed an increase in
decimal64 overflow from 74.42 to 94.57 ns. After the carry check that
case measured 87.70 to 45.75 ns in the rerun. Variation was substantial.
For example, the baseline short BID32 remainder had a 120–855 ns
interquartile range in the rerun. Keep results from different baselines
separate when comparing revisions.
