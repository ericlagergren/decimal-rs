# Mixing BID and DPD in arithmetic

[All 36 results](mixed.csv) give median ns/op, after divided by before,
and the first and third quartiles for each build. Each of the six left
operand types has one same-encoding addition control and five operations
with the other encoding of the same width. The operands are 123.45 and
2.50 in that order. The result retains the encoding on the left.

| Expression | Explicit conversion, ns | Direct, ns |
| --- | ---: | ---: |
| Bid64 + Dpd64 | 22.78 | 20.16 |
| Dpd64 + Bid64 | 39.47 | 27.55 |
| Bid128 × Dpd128 | 22.22 | 19.72 |
| Dpd128 × Bid128 | 79.33 | 38.53 |
| Bid32 ÷ Dpd32 | 40.43 | 40.56 |

The median of the 30 mixed ratios was 0.770. Direct operations skip
the intermediate encode and decode. The dividend and divisor above
illustrate how small that saving can be relative to the arithmetic.
Small differences are difficult to distinguish from run-to-run variation.
These short coefficients and one host give no estimate for arbitrary inputs.

## Reproducing the comparison

Use [the benchmark](../numkit/benches/mixed.rs) as the main file of a separate
Rust 2024 release binary with a path dependency on numkit, default
features. The baseline was [e9bbdd7](https://github.com/ericlagergren/numkit/commit/e9bbdd76613f1ab2922ea51844f101c7588e61dd).
In the baseline copy, replace the right operand `black_box(y)` in the
timed mixed expression with `<$lhs>::from(black_box(y))`. Leave the
same-encoding control unchanged. Both versions check each result's raw
bits against the explicit conversion before timing. To run the new
version alone, use `cargo bench --bench mixed`.

Rust 1.100.1 on a shared Linux x86-64 AMD EPYC 9V74 host. Pin both
executables to CPU 6. Alternate which build runs first for 16 process
pairs. Each batch doubles from 128 iterations until it lasts at least
5 ms. Divide elapsed nanoseconds in the last batch by its iteration
count. Compute medians and exclusive quartiles across the 16 samples
per build. Ratios use unrounded medians.

## Control check

A [randomized follow-up](bid32/README.md) repeated this measurement with
the retained binaries and six workloads on fresh builds.

The same-encoding Bid32 addition control moved from 19.03 to 21.33
ns/op. Its interquartile ranges overlapped (18.24–21.45 and 17.79–24.84).
A second check used a separate process per control, CPU time from
`wait4` including process startup, and 20 alternating pairs pinned to
the same CPU. The 12% increase did not repeat at that magnitude.
The measurements cannot exclude a smaller slowdown.

| Addition | Iterations per process | Before CPU ns/op | After CPU ns/op |
| --- | ---: | ---: | ---: |
| Bid32 | 1800000 | 19.14 | 19.78 |
| Dpd32 | 1400000 | 26.84 | 25.41 |
| Bid64 | 1800000 | 21.58 | 20.79 |
| Dpd64 | 1300000 | 35.08 | 35.56 |
| Bid128 | 1500000 | 25.09 | 24.83 |
| Dpd128 | 650000 | 64.25 | 62.14 |
