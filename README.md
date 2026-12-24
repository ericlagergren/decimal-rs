# decimal

Decimal arithmetic for Rust. Use it for money, tax, database `NUMERIC`
columns and anything else where `0.1 + 0.2` must equal `0.3`.

- **Fixed point** for amounts with a known number of decimal places.
- **IEEE 754 decimal floating point** from 32 to 256 bits, in both encodings.
- **Arbitrary precision** when you need more digits, or want to choose the
  precision at runtime.

The default build is `no_std` and never allocates. Every type supports
arithmetic, rounding, roots, logarithms and trigonometry, and converts to and
from the others.

## Get started

```toml
[dependencies]
decimal = { git = "https://github.com/ericlagergren/decimal-rs" }
```

The crate needs Rust 1.94 or later. Here is a price with 8.25% sales tax:

```rust
use decimal::{Fixed64, Rounding, dec};

type Cents = Fixed64<2>;
const TAX: Fixed64<4> = dec!(0.0825 as Fixed64<4>);

let price: Cents = "59.97".parse()?;
let tax: Cents = price.checked_mul_to(TAX, Rounding::HalfUp)?;
let total = price.checked_add(tax)?;
assert_eq!(total.to_string(), "64.92");
# Ok::<(), decimal::ConversionError>(())
```

## Which type should I use?

If you are unsure, use `Fixed64<2>` for money and `d128` for everything else.

| You have | Use | Why |
| --- | --- | --- |
| Prices, balances, invoices or tax | `Fixed64<2>`, or `Fixed128<S>` for more digits | The number of decimal places never changes, and you choose how to round |
| A SQL `NUMERIC(P, S)` column | `Numeric<P, S>` | Enforces the same limits as the column |
| Token amounts with 18 places | `Fixed256<18>` | Holds a signed 256-bit integer |
| Rates, measurements or mixed magnitudes | `d128` | 34 digits, a floating exponent and ordinary operators |
| More digits, or input of any length | `Decimal` | Grows as needed. Requires the `alloc` feature |
| Prices of different scales, or a replacement for `rust_decimal` | `DotNetDecimal` | Operators, `Eq`, `Ord` and `Hash`, with up to 28 places. Same bits as `System.Decimal` in .NET |
| Many small values with different scales | `Compact64` | Eight bytes, scale included |

You can mix types in one program and convert where they meet. The
[type reference](SUPPORT.md#types) lists the size and range of all of them.

Decimals cannot represent 1/3 or √2 exactly either. For geometry, simulation
or machine learning, `f64` is just as accurate and much faster.

## Common tasks

### Split an amount without losing a cent

```rust
use decimal::{Fixed64, dec};

type Cents = Fixed64<2>;

let mut shares = [Cents::ZERO; 3];
dec!(100.00 as Cents).allocate_into(&[1u32, 1, 1], &mut shares)?;
assert_eq!(shares.map(|x| x.to_string()), ["33.34", "33.33", "33.33"]);
# Ok::<(), decimal::ConversionError>(())
```

### Calculate with floating point

`d32`, `d64`, `d96`, `d128` and `d256` work with the usual operators and round
to the precision of the type.

```rust
use decimal::d128;

let celsius: d128 = "36.6".parse()?;
let fahrenheit = celsius * "1.8".parse::<d128>()? + "32".parse::<d128>()?;
assert_eq!(fahrenheit, "97.88".parse::<d128>()?);
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Convert between types

`try_from_exact` returns an error if the value would change.
`try_from_rounded` rounds once, the way you ask.

```rust
use decimal::{DecimalConvert, Fixed64, Rounding, d64};

type Cents = Fixed64<2>;

let x: d64 = "1.245".parse()?;
assert!(Cents::try_from_exact(&x).is_err());
let cents = Cents::try_from_rounded(&x, Rounding::HalfEven)?;
assert_eq!(cents.to_string(), "1.24");
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Choose the precision

Enable the `alloc` feature to use `Decimal`. A `Context` sets the precision and
rounding, and records what happened along the way.

```rust
use decimal::{Context, Decimal, Status};

let mut cx = Context::new(40)?;
let third = cx.div(&Decimal::ONE, &Decimal::from(3));
assert_eq!(third.to_string(), "0.3333333333333333333333333333333333333333");
assert!(cx.status().contains(Status::INEXACT));

// Apply the context to a whole expression.
let (a, b, c) = (Decimal::from(10), Decimal::from(4), Decimal::from(3));
let x = cx.eval_with((&a, &b, &c), |(a, b, c)| (a - b) / c)?;
assert_eq!(x.to_string(), "2");
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Write code for any decimal type

```rust
use decimal::{ConversionError, DecimalMath, Fixed64, d64};

fn compound<T: DecimalMath>(amount: &T, growth: &T, years: i32) -> Result<T, ConversionError> {
    amount.try_mul(&growth.try_powi(years)?)
}

let x: Fixed64<4> = compound(&"100".parse()?, &"1.05".parse()?, 2)?;
assert_eq!(x.to_string(), "110.2500");
let y: d64 = compound(&"100".parse()?, &"1.05".parse()?, 2)?;
assert_eq!(y, "110.25".parse::<d64>()?);
# Ok::<(), Box<dyn std::error::Error>>(())
```

### Use it with other crates

Turn on the feature with the same name: `serde`, `serde_json`, `sqlx`,
`diesel`, `postgres-types`, `num-traits`, `rand`, `proptest`,
[and others](SUPPORT.md#cargo-features).

## Good to know

- **Fixed-point types have no operators.** Overflow and division by zero are
  errors, so arithmetic uses methods such as `checked_add`. `DotNetDecimal` is
  the exception. Its operators panic instead.
- **`/` on `Decimal` keeps 16 digits.** Use a `Context` for more. `+`, `-` and
  `*` are exact.
- **Exact results can be huge.** `1e9999990 + 1` has ten million digits. Use a
  `Context` for input you do not trust.
- **Start from text, not `f64`.** `Decimal::from(0.1)` is the exact value of
  the binary float, 0.1000000000000000055…. Use `"0.1".parse()` or `dec!(0.1)`.
- **Floating types have no `Eq` or `Ord`,** because NaN is not equal to itself.
  Use `total_cmp` to sort.
- **The last digit of `exp`, `sin` and similar functions is not guaranteed.**
  Basic arithmetic and square roots are always rounded correctly. See
  [accuracy](SUPPORT.md#accuracy).

## Examples

| Example | What it does |
| --- | --- |
| [`split_bill`](examples/split_bill.rs) | Splits $10 three ways, then refunds exactly what each person paid |
| [`loan`](examples/loan.rs) | Builds a loan schedule that ends at zero |
| [`vwap`](examples/vwap.rs) | Averages trades by volume and rounds once |
| [`amount`](examples/amount.rs) (`alloc`) | Calculates tax on a subtotal |
| [`json_import`](examples/json_import.rs) (`alloc`) | Prepares JSON values for a `NUMERIC` column |
| [`dotnet`](examples/dotnet.rs) | Reads `System.Decimal` values |
| [`calibration`](examples/calibration.rs) | Recovers a small signal with fused multiply-add |
| [`toolpath`](examples/toolpath.rs) | Measures a 3D move with generic code |
| [`rotation`](examples/rotation.rs) (`alloc`) | Computes sine and cosine to 50 places |

```sh
cargo run --example split_bill
cargo run --features alloc --example amount
```

Four [larger programs](examples/README.md) check Treasury auction prices,
revalue foreign invoices, bill cloud usage and measure clock drift.

## More

- [Reference](SUPPORT.md): types, features, data formats and limits
- API documentation: `cargo doc --all-features --open`
- [Verification](VERIFICATION.md) and [proofs](proofs/README.md): how the
  arithmetic is tested
- [Benchmarks](comparison/README.md) against other decimal libraries

## Development

```sh
cargo test --locked --all-features
cargo test --locked
rustup target add wasm32-unknown-unknown
tools/lint.sh
```

Formatting needs the nightly toolchain named in `rust-nightly.txt`.

```sh
rustup toolchain install "$(cat rust-nightly.txt)" --profile minimal --component rustfmt
tools/fmt.sh --check
```

## License

[BSD-3-Clause](LICENSE)
