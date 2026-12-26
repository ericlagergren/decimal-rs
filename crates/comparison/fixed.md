# Fixed-width arithmetic

These measurements compare [9405b57](https://github.com/ericlagergren/numkit/commit/9405b57dc1633ba0bdfce7e4d149978641ede96e)
with the bounded backend. Both builds enabled arbitrary precision, the default
at the time of measurement, on x86-64 Linux with Rust 1.100.1 and Cargo's release
profile. The host reported an AMD EPYC 9V74. Both processes ran on logical
CPU 2. A shared virtual host can introduce substantial timing noise.

## Timings

The [same benchmark](../numkit/benches/fixed.rs) ran 16 times per build. Each
round ran both binaries, reversing their order on alternate rounds. Each
operation doubled its loop count from 32 until a sample took at least
8 ms. The table reports the median elapsed nanoseconds per iteration
and the ratio of unrounded medians. Inputs and results pass through
`black_box`. Setup, validation and printing are outside the timed loop.
The printed results matched across builds for all 18 operations.
See [all 576 samples](fixed.csv).

| Operation | Before, ns | After, ns | Speedup |
|---|---:|---:|---:|
| d32 add | 56.1 | 23.5 | 2.39× |
| d64 add | 57.1 | 23.6 | 2.42× |
| d64 generic add | 63.4 | 27.5 | 2.31× |
| d64 mul | 55.1 | 22.1 | 2.49× |
| d64 div | 104.4 | 58.7 | 1.78× |
| d64 overflow | 119.0 | 60.9 | 1.96× |
| d64 sqrt | 131.3 | 53.3 | 2.46× |
| d64 generic sqrt | 145.7 | 59.0 | 2.47× |
| d64 sin | 21577.1 | 17042.5 | 1.27× |
| d128 add | 472.5 | 363.4 | 1.30× |
| d128 generic add | 497.6 | 391.5 | 1.27× |
| d128 sqrt | 1460.7 | 612.6 | 2.38× |
| d128 fma | 1567.3 | 1030.4 | 1.52× |
| DotNetDecimal add | 10423.7 | 391.5 | 26.63× |
| Fixed64 add | 1.1 | 1.2 | 0.86× |
| Fixed96 div | 223.7 | 51.0 | 4.39× |
| Fixed128 mul | 232.9 | 89.1 | 2.61× |
| Fixed128 sqrt | 3098.2 | 1315.9 | 2.35× |

These are individual operands, not a throughput estimate for a workload.
The signed Fixed64 add already used checked primitive addition. Its small
slowdown is close to the cost of the measurement loop. The DotNetDecimal
case intentionally spans the whole scale range. It adds the largest
coefficient at scale zero to one unit at scale 28. The d128 add aligns
two 34-digit coefficients ten places apart.

To repeat the comparison, copy `crates/numkit/benches/fixed.rs` and the corresponding
`[[bench]]` stanza into a checkout of the baseline. Build both with
`cargo build --locked --release --bench fixed --message-format=json`.
On versions with opt-in arbitrary precision, add `--features alloc`.
The artifact's `executable` field gives the path to run. Each output line
contains the name, iteration count, total nanoseconds and result, separated
by tabs. Divide column three by column two before taking medians.

Two smaller clients time single `Fixed*` products and quotients.
[natural_scales.rs](natural_scales.rs) covers operands and results of
different scales, and [product_limits.rs](product_limits.rs) equal scales up to
the largest. Neither belongs to a Cargo target. Build one against the library
of each revision, from the repository root:

```sh
cargo build --locked --release -p numkit --lib
rustc -O --edition=2024 -Ldependency=target/release/deps \
    --extern numkit=target/release/libnumkit.rlib crates/comparison/natural_scales.rs
./natural_scales
```

Each line of output holds the name, iteration count and total nanoseconds.

## Allocation checks

A separate host probe counted calls to alloc, alloc_zeroed and realloc
over 256 iterations per operation with preconstructed inputs. Entries
are calls per operation. Allocator instrumentation was disabled for timing.

| Operation | Before | After |
|---|---:|---:|
| d64 add, 123.45 + 2.50 | 0 | 0 |
| d64 sqrt, 123.45 | 0 | 0 |
| d64 maximum + maximum, rounding down | 1 | 0 |
| d128 aligned add, direct or generic | 18 | 0 |
| d128 sqrt, 123.45 | 41 | 0 |
| DotNetDecimal add, scale gap 28 | 506 | 0 |
| Fixed128<38> multiply, 1 × 1 | 8 | 0 |
| Fixed128<38> sqrt, 1 | 72 | 0 |

CI links a [standalone client](../../tools/noalloc) without a global allocator.
Its own workspace isolates feature resolution. It exercises all fourteen
fixed-width numeric types, the generic API, text, and conversions from all DPD widths.
A host run enables `numkit/alloc` and counts calls around these operations
and selected wide intermediates. This second check catches regressions
specific to feature-enabled builds on the exercised paths.

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --manifest-path tools/noalloc/Cargo.toml --release --target wasm32-unknown-unknown
cargo run --locked --manifest-path tools/noalloc/Cargo.toml --release --features count
```

## Correctness checks

`cargo test --features alloc --release --test bounded` generates 32,768 raw operand triples
per width and encoding (196,608 triples in total) with seed 7219 and cycles through eight rounding
modes. It compares the bounded backend against the arbitrary-precision
context, including result encodings and flags for add, subtract, multiply,
divide, fused multiply-add, remainder, directed square root, scaling,
quantization and integral rounding. It also checks the bits of adjacent
values and the default square root and remainder. The two paths share
encoding and rounding rules. The GCC BID and Python Fraction comparisons in `tools/check.sh`
provide independent checks. The same script generates representable
inputs for 1,154 trigonometric comparisons per encoding with mpmath 1.3.0,
including values near the largest stored exponent of each format.

Elementary functions use guard digits. These checks do not establish
correct rounding for every transcendental input. The reciprocal-of-turn
table is generated by `python3 tools/constants.py` at two working precisions.
Only the 160-digit window needed for the operand is read at runtime.
