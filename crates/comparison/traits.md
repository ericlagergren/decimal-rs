# Cost of the decimal trait refactor

[Measurements](traits.csv) cover 36 fixed-width and 198 interchange
cases. Compare the after/before ratio for one operation at a time.
A value below one means the revised build took less time. The runs
measure complete calls, including checked results and static dispatch.
Changes in the underlying arithmetic also contribute.

## Reproduce the experiment

The baseline [50a97db](https://github.com/ericlagergren/numkit/commit/50a97dbce97aaaeedef6de0ea3ad1642bb47c925)
already included Fixed256 and coefficient and packing changes. The
candidate included native remainder and addition overflow handling.
Later corrections for exp2, exp_m1, ln_1p and hyperbolic functions fall
outside this comparison.

Use Rust 1.100.1 with default features. From each repository root, save
the corresponding compiler-artifact executable paths separately.

```sh
cargo build --release --locked --bench fixed --message-format=json-render-diagnostics
cargo build --release --locked --bench interchange --message-format=json-render-diagnostics
```

Pin both binaries to one CPU and alternate starting order. The recorded
run used CPU 6 of a shared Linux x86-64 AMD EPYC 9V74 host. Both programs
use `black_box` and exclude parsing and output.

| Harness | Sampling |
| --- | --- |
| [Fixed](../numkit/benches/fixed.rs) | 12 process pairs, doubling from 32 calls to at least 8 ms. Printed values agreed after the BID rename. |
| [Interchange](../numkit/benches/interchange.rs) | Two process pairs, each with 16 alternating BID/DPD rounds. Double from 128 to at least 3 ms. Check equal BID result words before timing. |

Divide final elapsed ns by iterations. Use every sample for medians and
Python's exclusive quartiles. Compute ratios before rounding. Samples
within a process can correlate and host load varied. Quartiles report
batch variation.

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

The decimal64 overflow case handles a top-quantum carry directly.
Scaled128 division and FMA and Fixed256 FMA had higher medians. The
measurement cannot attribute those changes to trait dispatch alone.

## Remainder

Aligned coefficients that fit `u128` can use native integer arithmetic.
Larger gaps still require multiple words.

| Inputs | Width | BID before ns | BID after ns | DPD before ns | DPD after ns |
|---|---:|---:|---:|---:|---:|
| short | 32 | 85.12 | 30.53 | 90.32 | 33.08 |
| full | 32 | 86.35 | 32.09 | 91.77 | 36.79 |
| short | 64 | 60.47 | 27.24 | 73.82 | 37.91 |
| full | 64 | 87.41 | 30.02 | 91.17 | 41.77 |
| short | 128 | 91.87 | 76.92 | 129.98 | 182.41 |
| full | 128 | 107.41 | 28.60 | 145.83 | 73.37 |

## Earlier measurements

Keep the [initial run](traits-initial.csv) and [overflow rerun](traits-overflow.csv)
separate. Both used [4815f2e](https://github.com/ericlagergren/numkit/commit/4815f2ebae169152b4d32905c117ab4844e532c9),
before signed scales, Fixed256, wide arithmetic and DPD packing merged.
They used CPU 2 with 20 fixed and four interchange pairs. Decimal64
overflow went from 74.42 to 94.57 ns initially and 87.70 to 45.75 ns
after the carry change. The rerun's baseline short BID32 remainder had
a 120–855 ns interquartile range.
