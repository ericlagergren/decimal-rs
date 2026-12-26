# Did BID32 addition slow down?

The [mixed arithmetic control](../mixed.md) rose from 19.03 to 21.33 ns/op.
Fresh runs could not reproduce a slowdown of that size. Both binaries
use the same addition kernel. One jumps to `add_round` and the other
inlines specialized decoding and packing. That observation alone cannot
explain the timings.

## Paired observations

Each ratio is candidate CPU time divided by baseline CPU time. For
123.45 + 2.50 the [retained binaries](retained.csv) gave 0.980 across 96
blocks with a nominal 95% sign interval of 0.957–0.991. The smaller
[driver](add.rs) gave these results in fresh builds against
[e9bbdd7](https://github.com/ericlagergren/numkit/commit/e9bbdd76613f1ab2922ea51844f101c7588e61dd).

| Case | Refactor ratio | Interval | Later ratio | Interval |
| --- | ---: | ---: | ---: | ---: |
| Short | 1.008 | 0.966–1.080 | 0.989 | 0.922–1.039 |
| Carry | 0.992 | 0.946–1.058 | 0.974 | 0.938–1.015 |
| Steering bits | 0.978 | 0.958–0.998 | 0.997 | 0.966–1.054 |
| Align | 0.964 | 0.944–1.020 | 1.025 | 0.990–1.088 |
| Exponent gap | 1.009 | 0.977–1.041 | 0.996 | 0.966–1.036 |
| Subnormal | 0.965 | 0.940–0.988 | 0.947 | 0.911–1.057 |

The [refactor samples](refactor.csv) used [4390761](https://github.com/ericlagergren/numkit/commit/439076153ce59fff3fb6862639faf4614e1bf817).
The [later samples](later.csv) used [24ed1d1](https://github.com/ericlagergren/numkit/commit/24ed1d1141a9aec993d5aef41160b19ef0c1bdc8).

## Repeat with fresh binaries

Build `add.rs` against each checkout as a Rust 2024 release client with
default features. The historical checkouts call the package `decimal`.
Use the name imported by `add.rs` in the client's `Cargo.toml` and set
`path` to the root of each checkout.

```toml
[dependencies]
numkit = { package = "decimal", path = "/path/to/checkout" }
```

Keep both executables. The recorded run used Rust
1.100.1 on Linux x86-64, AMD EPYC 9V74. [run.py](run.py) pins CPU 6.

```sh
python3 run.py ./before ./after result.csv short carry steered align gap tiny
```

Each process performs 1,500,000 additions. The script sums user and
system time from `wait4`. Seed 7219 selects ABBA or BAAB order per block.
Divide the mean of the B times by the mean of the A times. Discard two
warmup blocks, then take the median of all 32 retained ratios per case.
The sign intervals assume independent blocks without a multiple-comparison
adjustment. Code placement, scheduling and serial dependence can affect them.
