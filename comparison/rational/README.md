# Native rational comparison

Run in this directory on Linux with libgmp-dev, libflint-dev, a C compiler, Python 3.11+ and stable Rust.

```sh
python3 generate.py > corpus.tsv
cargo run --release --locked > raw.csv
python3 summarize.py < raw.csv
```

The standalone executable is the only component linking the C libraries. All four
libraries see the same seeded 32 pairs of reduced signed fractions per cell.
Both magnitudes have the indicated bit length. The fixed types participate only
where all results are guaranteed to fit. Every result is checked against Python
Fraction before timing. Construction, parsing and formatting are excluded.
GMP and FLINT reuse a destination. The -new variants initialize and clear
a temporary per operation. Rust produces owned results.

Each cell reports the median ns/op of eleven batches after calibrating each
implementation to at least 1.5 ms per batch. Starting order and direction vary.
Base and candidate execute sequentially. Use repeated runs for small differences.
Independent pairs, shared denominators, reciprocals and identical values measure
different paths and should be analyzed separately.

The gcd rows use positive random integers of the indicated width. They
compare the production Lehmer source with a recursive half-GCD prototype,
Malachite Natural, FLINT fmpz and GMP mpz. All results are checked
against Python math.gcd. The prototype uses signed matrices of arbitrary
precision. Inside a recursive call, prefixes up to 8,192 bits accumulate
the transformation using the production Lehmer blocks and two unsigned
columns. The outer loop finishes directly with Lehmer at 2,048 bits.
Both cutoffs are experimental. The native workflow times each revision's
own half.rs with the same inputs and timing harness.
Run `cargo test --release --locked` here for the matrix and GCD tests.

Malachite-roundtrip measures a possible GCD backend with the current public
BigUint representation. Both input conversions and the output conversion
are timed. Malachite alone takes native Natural operands. The adapter targets
the benchmark runners with Malachite's default 64-bit limbs. It adds no
dependency or feature to decimal. The comparison does not measure the cost of
migrating every arithmetic operation or changing the public API.
