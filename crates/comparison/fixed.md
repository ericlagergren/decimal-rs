# Fixed-width kernels

The bounded backend replaced several allocating arithmetic paths. This
report compares it with [9405b57](https://github.com/ericlagergren/numkit/commit/9405b57dc1633ba0bdfce7e4d149978641ede96e).
Both revisions enabled arbitrary precision, then a default. The run used
Rust 1.100.1, release mode and CPU 2 of a shared Linux x86-64 AMD EPYC 9V74.

## Timings

Each row gives median ns/op and the unrounded before/after ratio over
16 alternating process pairs. [All 576 samples](fixed.csv) cover 18
operations whose printed results agreed. `Fixed64` already used checked
primitive addition, so the small change there is close to loop cost. The
.NET addition spans the full scale range. The d128 sum aligns two
34-digit coefficients ten places apart.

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

## Reproduce the measurement

Use the same [benchmark source](../numkit/benches/fixed.rs) and Cargo bench
stanza in both revisions. Build from each checkout with
`cargo build --locked --release --bench fixed --message-format=json`,
adding `--features alloc` where necessary. Save the executable path
from the compiler artifact. Pin both binaries to one available CPU
and alternate which starts first.

Each operation doubles its count from 32 to at least 8 ms. Divide the
third output field (elapsed ns) by the second (iterations). The loop
includes `black_box` barriers and excludes setup, validation and output.

For isolated product and quotient cases, use [natural_scales.rs](natural_scales.rs)
for different scales or [product_limits.rs](product_limits.rs) for the
same scale through the limit. Build as a standalone client from the
repository root. The dependency search below accommodates Cargo layouts
with multiple artifact directories on Linux.

```bash
cargo build --locked --release -p numkit --lib
paths=()
while IFS= read -r dir; do
    paths+=("-Ldependency=$dir")
done < <(find target/release -type f \( -name '*.rlib' -o -name '*.so' \) -printf '%h\n' | sort -u)
rustc -O --edition=2024 "${paths[@]}" --extern numkit=target/release/libnumkit.rlib \
    crates/comparison/natural_scales.rs -o target/natural_scales
target/natural_scales
```

## Allocation checks

The host counter measured `alloc`, `alloc_zeroed` and `realloc` over 256
iterations with prebuilt operands. Each cell gives calls per operation.
The timed binaries ran without that counter.

| Operation | Before | After |
|---|---:|---:|
| d64 add, 123.45 + 2.50 | 0 | 0 |
| d64 sqrt, 123.45 | 0 | 0 |
| d64 maximum + maximum, rounding down | 1 | 0 |
| d128 aligned add, direct or generic | 18 | 0 |
| d128 sqrt, 123.45 | 41 | 0 |
| DotNetDecimal add, scale gap 28 | 506 | 0 |
| `Fixed128<38>` multiply, 1 × 1 | 8 | 0 |
| `Fixed128<38>` sqrt, 1 | 72 | 0 |

CI builds a [separate workspace](../../tools/noalloc) so other packages
cannot enable features implicitly. The WebAssembly build checks linking
without a global allocator. The host run counts allocations with `alloc`
enabled on selected operations, conversions and wide intermediates.

```sh
rustup target add wasm32-unknown-unknown
cargo build --locked --manifest-path tools/noalloc/Cargo.toml --release --target wasm32-unknown-unknown
cargo run --locked --manifest-path tools/noalloc/Cargo.toml --release --features count
```

## Correctness checks

Run `cargo test --locked --features alloc --release --test bounded`.
[The test](../numkit/tests/bounded.rs) cycles through all ten modes with seed 7219
and 32,768 triples per standard width and encoding. It compares words and
flags with the context path for arithmetic, FMA, remainder, roots, scaling,
quantization and integral rounding. It also checks neighbors.

The two paths share encoding and rounding logic. [External checks](../../VERIFICATION.md)
use GCC, Fraction and mpmath. The historical trigonometry run included
1,154 cases per encoding near small and very large arguments. For current
reduction budgets see [large radian arguments](../../SUPPORT.md#large-radian-arguments).
