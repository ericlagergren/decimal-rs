# numkit

numkit is a Rust library for fixed-point and floating-point decimal
arithmetic. It also supports exact fractions, intervals, complex numbers,
dual numbers, elementary functions, and statistics.
Enable the `alloc` feature for arbitrary-precision decimals and rationals.

**In development.** There are no releases yet. Backward compatibility is
not guaranteed. The crate uses Rust 2024 and requires Rust 1.94 or
later.

## Get started

Add the Git dependency to your `Cargo.toml`. The default build needs only
`core`. Pin a Git revision if you need a particular API.

```toml
[dependencies]
numkit = { git = "https://github.com/ericlagergren/numkit" }
```

Suppose three people split a $10 bill. Dividing and rounding each share to
$3.33 leaves a cent unpaid. `allocate_into` gives the extra cent to the
first person when the remainders tie.

```rust
use numkit::{ConversionError, Fixed64};

type Cents = Fixed64<2>;

fn main() -> Result<(), ConversionError> {
    let bill: Cents = "10.00".parse()?;
    let mut shares = [Cents::ZERO; 3];
    bill.allocate_into(&[1u32, 1, 1], &mut shares)?;

    assert_eq!(shares.map(Cents::raw), [334, 333, 333]);
    let paid = shares[0].checked_add(shares[1])?.checked_add(shares[2])?;
    assert_eq!(paid, bill);
    Ok(())
}
```

The `2` in `Fixed64<2>` counts decimal places. `raw()` returns the integer
number of cents. Parsing `"10.001"` into this type returns
`ConversionError::Inexact`. Use `parse_round` with an explicit rounding mode
when you want to accept fractions of a cent.

## Choose a number type

| What do you need? | Start with | What it preserves |
| --- | --- | --- |
| A unit, such as a cent or a millisecond | `Fixed64<2>` or `Fixed64<3>` | The scale of every result |
| A database column's precision and scale | `Numeric<12, 2>` | At most 12 digits, two after the point |
| A scale carried by each input | `Scaled128`, `Compact64` or `DotNetDecimal` | A per-value scale, with a .NET layout for `DotNetDecimal` |
| A count of significant digits | `d64` or `d128` | 16 or 34 digits of decimal floating-point precision |
| A wire encoding | `Bid64` or `Dpd64` | Binary integer or densely packed decimal bits |
| An exact ratio, such as one third | `Rational64` | A reduced fraction as long as both components fit |
| Precision selected at runtime | `Decimal` with `Context` | Input digits and a separate policy for arithmetic, with `alloc` |

The [type reference](SUPPORT.md#numeric-types) lists widths and limits.
For bounds on a result, see [intervals and balls](SUPPORT.md#closed-intervals).
For derivatives, complex arithmetic and ordered keys, see
[composite types](SUPPORT.md#composite-types).

## Choose where to round

Three units at $1.245 each cost $3.735. With ties to even, rounding the
unit price to cents first gives $3.72. Rounding the total once gives $3.74.

```rust
use numkit::{ConversionError, Fixed64, Rounding, dec};

fn main() -> Result<(), ConversionError> {
    let price = dec!(1.245 as Fixed64<3>);
    let count = dec!(3 as Fixed64<0>);
    let total: Fixed64<2> = price.checked_mul_to(count, Rounding::HalfEven)?;
    assert_eq!(total.raw(), 374);
    Ok(())
}
```

`dec!` checks the literal at compile time. For external data, parse the
decimal text directly. A binary float such as `0.1_f64` already differs
from one tenth before any decimal conversion takes place.

For a sequence of products, [accumulate them exactly](SUPPORT.md#streaming-accumulation)
and round at the end. If you need to know whether an operation lost digits,
use a floating-point `*_round` method.

```rust
use numkit::{Rounding, Status, d64, dec};

fn main() {
    let (third, flags) = d64::ONE.div_round(dec!(3 as d64), Rounding::HalfEven);
    assert_eq!(third.to_string(), "0.3333333333333333");
    assert!(flags.contains(Status::INEXACT));
}
```

`d64` is an alias for `Bid64`. Its ordinary operators use nearest-even
rounding and discard the flags. `InterchangeContext` collects them across
operations without an allocator.

## Set a precision at runtime

To use `Decimal`, `Context` and `Rational`, enable `alloc` in your dependency
entry. This works in `no_std` programs with an allocator. The `std` feature
includes `alloc`.

```toml
numkit = { git = "https://github.com/ericlagergren/numkit", features = ["alloc"] }
```

```rust
use numkit::{Context, Decimal, Status};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut cx = Context::new(6)?;
    let amount: Decimal = "10.00".parse()?;
    let share = cx.div(&amount, &Decimal::from(3));
    assert_eq!(share.to_string(), "3.33333");
    assert!(cx.status().contains(Status::INEXACT));
    Ok(())
}
```

Here `6` means six significant digits. Plain `Decimal` division uses 16.
Exact operations such as `+` can expand large exponent gaps into millions
of digits. [Set limits on untrusted inputs](SUPPORT.md#arbitrary-precision-and-context).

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
