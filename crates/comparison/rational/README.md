# Compare exact rational arithmetic

Run from `crates/comparison/rational/` on Linux with stable Rust, Python 3.11
or later, a C compiler, `libgmp-dev` and `libflint-dev`. The standalone
executable links the C libraries. The main numkit crate has no such
dependency.

```sh
python3 generate.py > corpus.tsv
cargo test --release --locked
cargo run --release --locked > raw.csv
python3 summarize.py < raw.csv
```

## Read a timing cell

[The generator](generate.py) supplies 32 seeded pairs of reduced signed
fractions per cell. Both component magnitudes have the indicated bit
length. Bounded types enter only when every result fits. Python Fraction
provides the expected results before timing. Group independent pairs,
shared denominators, reciprocals and identical operands separately.

[The harness](src/main.rs) calibrates each implementation to at least
1.5 ms and takes the median ns/op across eleven batches. It varies starting
order and direction. Construction, parsing and formatting are outside the
clock. GMP and FLINT reuse a destination. The `-new` variants initialize
and clear a temporary per call. Rust returns owned values. Revisions run
sequentially, so repeat small differences.

## Read the integer rows

Positive inputs of the stated width are checked against Python `math.gcd`.
The [experimental implementation](src/half.rs) uses signed matrices,
production Lehmer blocks for prefixes up to 8,192 bits and a 2,048-bit
outer cutoff. Both thresholds are experimental. The native job runs each
revision's implementation with the same harness and inputs.

The [Malachite adapter](src/backend.rs) includes both input conversions
from `BigUint` and the output conversion in `Malachite-roundtrip`. The
native row starts with `Natural` operands. This assumes the runner's default
64-bit limbs. The comparison isolates one backend operation, leaving a
full representation change unmeasured.
