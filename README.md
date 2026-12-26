# numkit

numkit is a Rust library for fixed-point and floating-point decimal
arithmetic. It also supports exact fractions, intervals, complex numbers,
dual numbers, elementary functions, and statistics.

**In development.** There are no releases yet. The API may change.
numkit uses the Rust 2024 edition and requires Rust 1.94 or later.

## Installation

Add the Git dependency to your `Cargo.toml`. Pin a revision if you need a
particular API.

```toml
[dependencies]
numkit = { git = "https://github.com/ericlagergren/numkit" }
```

The default build uses only `core`. Enable `alloc` for arbitrary-precision
decimals and rationals. The `std` feature includes `alloc`.

## Guides

- [Choose a number type](docs/guides/README.md)
- [Split a bill in whole cents](docs/guides/allocation.md)
- [Choose where to round](docs/guides/rounding.md)
- [Set precision at runtime](docs/guides/precision.md)

## Explore the library

- [Run the examples](crates/numkit/examples/README.md) to reconcile an invoice, check
  Treasury prices or estimate clock drift from the included data.
- [Look up an operation](SUPPORT.md) or [choose Cargo features](SUPPORT.md#cargo-features)
  for Serde, JSON numbers, PostgreSQL and other integrations.
- [Try experimental real expressions](crates/real/README.md) in the separate
  `numkit-real` crate.
- [Run the checks](VERIFICATION.md), inspect the [proofs](proofs/README.md)
  or [compare benchmarks](crates/comparison/README.md). The [roadmap](docs/roadmap/README.md)
  separates current capabilities from proposed work.

From a checkout, build the full API reference and run the sample programs'
tests with the following commands.

```sh
cargo doc --locked --no-deps --all-features --open
cargo test --locked --features alloc --examples
```

Licensed under [BSD-3-Clause](LICENSE). See also [LICENSE-Go](LICENSE-Go).
