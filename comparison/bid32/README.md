# BID32 addition after mixed arithmetic

The [original short addition control](../mixed.md) moved from 19.03
to 21.33 ns on a shared host. This follow-up found no reproducible
slowdown. The arithmetic kernel is unchanged across the API refactor.
In the retained x86-64 binaries, the old Add implementation sets the
rounding mode and jumps to add_round. The new implementation contains
the specialized decoding and packing code directly. Both call the same
out-of-line addition.
The disassembly alone cannot establish a performance change.

## Results

For the original 123.45 + 2.50 workload the [retained binaries](retained.csv)
gave a median paired ratio of 0.980, with a nominal 95% sign interval of
0.957–0.991 over 96 blocks. A ratio above one means the later build took
more time. Fresh builds using a smaller driver gave the following results.
The baseline was [e9bbdd7](https://github.com/ericlagergren/decimal-rs/commit/e9bbdd76613f1ab2922ea51844f101c7588e61dd)
in both comparisons. [Refactor data](refactor.csv) is from
[4390761](https://github.com/ericlagergren/decimal-rs/commit/439076153ce59fff3fb6862639faf4614e1bf817)
and [later data](later.csv) from
[24ed1d1](https://github.com/ericlagergren/decimal-rs/commit/24ed1d1141a9aec993d5aef41160b19ef0c1bdc8).

| Case | Refactor ratio | Interval | Later ratio | Interval |
| --- | ---: | ---: | ---: | ---: |
| Short | 1.008 | 0.966–1.080 | 0.989 | 0.922–1.039 |
| Carry | 0.992 | 0.946–1.058 | 0.974 | 0.938–1.015 |
| Steering bits | 0.978 | 0.958–0.998 | 0.997 | 0.966–1.054 |
| Align | 0.964 | 0.944–1.020 | 1.025 | 0.990–1.088 |
| Exponent gap | 1.009 | 0.977–1.041 | 0.996 | 0.966–1.036 |
| Subnormal | 0.965 | 0.940–0.988 | 0.947 | 0.911–1.057 |

## Method

Build [add.rs](add.rs) as a Rust 2024 binary with a path dependency
on each checkout, default features, release profile, Rust 1.100.1.
Keep a copy of each executable. Run the following for each candidate.

```sh
python3 run.py ./before ./after result.csv short carry steered align gap tiny
```

The host reported an AMD EPYC 9V74 running Linux x86-64. The [driver](run.py)
pins processes to CPU 6 and uses user plus system CPU time from wait4.
Each process executes 1,500,000 additions. Each block randomly chooses
ABBA or BAAB order with seed 7219. Divide the average of both B process
times by the average of both A times, then take the median of those
ratios. Discard two warmup blocks and retain every subsequent observation,
including outliers. The original binaries accepted just the Bid32 case.
The rebuilds used 32 blocks per case. The sign intervals assume independent
blocks and have no multiple-comparison adjustment. Host load, code layout
and serial dependence can affect these estimates. This experiment cannot
rule out small changes or predict performance on other CPUs.
