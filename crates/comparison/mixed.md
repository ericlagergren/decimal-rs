# Arithmetic across BID and DPD

When the widths agree, `x + y` keeps the left encoding. Converting y first
forces an extra encode and decode. [The benchmark](../numkit/benches/mixed.rs)
checks the result bits against explicit conversion before timing either path.

The [36 recorded cases](mixed.csv) combine 30 mixed operations with six
same-encoding addition controls. Each uses 123.45 on the left and 2.50 on
the right. The median direct/explicit ratio for the mixed operations was
0.770. Savings depend on how much of the call goes to arithmetic itself.
For example, the two BID32 division times below are nearly identical.

| Expression | Explicit conversion, ns | Direct, ns |
| --- | ---: | ---: |
| Bid64 + Dpd64 | 22.78 | 20.16 |
| Dpd64 + Bid64 | 39.47 | 27.55 |
| Bid128 × Dpd128 | 22.22 | 19.72 |
| Dpd128 × Bid128 | 79.33 | 38.53 |
| Bid32 ÷ Dpd32 | 40.43 | 40.56 |

## Repeat the comparison

Run `cargo bench --locked --bench mixed` at the repository root for the
direct operations. To compare revisions, build two separate Rust 2024
release clients with the benchmark as their main file. Use default features
and path dependencies. The [baseline](https://github.com/ericlagergren/numkit/commit/e9bbdd76613f1ab2922ea51844f101c7588e61dd)
used `<$lhs>::from(black_box(y))` in place of `black_box(y)` only for the
right operand in timed mixed expressions.

The recorded run used Rust 1.100.1 and CPU 6 on a shared Linux x86-64
AMD EPYC 9V74. Alternate the first executable across 16 process pairs.
Double from 128 iterations to at least 5 ms. Compute ns/op from each final
batch, exclusive quartiles and ratios of unrounded medians.

## Check the controls

BID32 addition went from 19.03 to 21.33 ns/op, with overlapping quartiles
of 18.24–21.45 and 17.79–24.84. The table below gives a second run with
one process per control and 20 alternating pairs. `wait4` CPU time includes
startup. The original 12% rise did not repeat. The
[randomized follow-up](bid32/README.md) also leaves smaller changes open.

| Addition | Iterations per process | Before CPU ns/op | After CPU ns/op |
| --- | ---: | ---: | ---: |
| Bid32 | 1800000 | 19.14 | 19.78 |
| Dpd32 | 1400000 | 26.84 | 25.41 |
| Bid64 | 1800000 | 21.58 | 20.79 |
| Dpd64 | 1300000 | 35.08 | 35.56 |
| Bid128 | 1500000 | 25.09 | 24.83 |
| Dpd128 | 650000 | 64.25 | 62.14 |
