# numkit

> [!NOTE]
> This crate is still in development and has no releases yet.
> Backward compatibility is not guaranteed.

Numeric types for Rust, including fixed-point and floating-point decimals,
exact rationals, intervals, complex numbers and dual numbers. Choose a type
for storage and a rounding policy for calculations. The [API guide](SUPPORT.md)
compares the formats.

Rust 2024, minimum Rust 1.94. CI tests Rust 1.94.0 and the latest stable
release. Pull requests run a subset, and `main` runs every feature
combination. The default build uses only `core`.
Unsafe code is denied except in one module of optional
x86-64 [vector instructions](SUPPORT.md#vector-instructions).

## Which type should I use?

Most programs need only one or two of the types below.

| You have | Use | Why |
| --- | --- | --- |
| Prices, balances, invoices or tax | `Fixed64<2>`, or `Fixed128<S>` for more digits | Every result has a known number of places, and rounding is always explicit |
| A SQL `NUMERIC(P, S)` column | `Numeric<P, S>` | Enforces the precision and scale of the column |
| Token amounts with 18 places | `Fixed256<18>` | Holds a signed 256-bit integer |
| Rates, measurements or mixed magnitudes | `d128` | 34 digits and a floating exponent, with ordinary operators. Like `f64`, it has no `Eq` or `Ord` |
| Any number of digits, or an unknown input | `Decimal` with `Context` | Precision is chosen at runtime. Needs `alloc` |
| Application code with prices of different scales, or a replacement for `rust_decimal` | `DotNetDecimal` | Operators, `Eq`, `Ord` and `Hash`, with up to 28 places. The same bits as `System.Decimal` in .NET |
| Many small values with different scales | `Compact64` | Eight bytes with the scale included |

If you are still unsure, use `Fixed64<2>` for money and `d128` for everything
else. `try_from_exact` converts between any two types or returns an error,
so one part of a program can use a different type from the rest.

Decimal types represent decimal fractions exactly, but not 1/3 or √2. For
geometry, simulation and machine learning, binary floats are the better
choice. They are much faster and no less accurate there.

## Choose a representation

- For a known unit such as cents, use `Fixed64<2>`. Use `Numeric<19, 2>`
  when the result must also fit a 19-digit column.
- For a scale supplied with each value, use `Scaled96`, `Scaled128` or
  `Scaled256`. Use `Compact64` for an eight-byte value with a smaller range.
- For a fixed number of significant digits, use `d64` or `d128`.
  The 96- and 256-bit formats extend the standard interchange widths.
- For a precision chosen at runtime, enable `alloc` and use `Decimal` with
  `Context`. Plain `Decimal` division rounds to 16 significant digits.

| Type | Storage | Arithmetic |
| --- | --- | --- |
| `Decimal` | Inline `u128` or heap-backed `BigUint` coefficient | General Decimal Arithmetic with a configurable context |
| `Bid32`, `Dpd32` | 4 bytes | 7 significant digits, adjusted Emax 96 |
| `Bid64`, `Dpd64` | 8 bytes | 16 significant digits, adjusted Emax 384 |
| `Bid96`, `Dpd96` | 12 bytes | 25 significant digits, adjusted Emax 1536 |
| `Bid128`, `Dpd128` | 16 bytes | 34 significant digits, adjusted Emax 6144 |
| `Bid256`, `Dpd256` | 32 bytes | 70 significant digits, adjusted Emax 1572864 |
| `Fixed32<S>` | 4 bytes | Signed 32-bit coefficient, scale S |
| `Fixed64<S>` | 8 bytes | Signed 64-bit coefficient, scale S |
| `Fixed96<S>` | 12 bytes | Signed 96-bit coefficient, scale S |
| `Fixed128<S>` | 16 bytes | Signed 128-bit coefficient, scale S |
| `Fixed256<S>` | 32 bytes | Signed 256-bit coefficient, scale S |
| `Scaled96` | 16 bytes | Signed 96-bit coefficient, runtime i32 scale |
| `Scaled128` | 20 bytes | Signed 128-bit coefficient, runtime i32 scale |
| `Scaled256` | 36 bytes | Signed 256-bit coefficient, runtime i32 scale |
| `Numeric<P, S>` | 1–32 bytes | Precision 1–76, signed compile-time scale |
| `Compact64` | 8 bytes | Signed 56-bit coefficient, runtime i8 scale |
| `DotNetDecimal` | 16 bytes | Unsigned 96-bit coefficient, separate sign and scale 0 to 28 |

Use `Fixed96<2>` for a twelve-byte integer number of cents. For data exchanged
as four words with C# use `DotNetDecimal`. For IEEE decimal interchange use
the numbered BID or DPD types. The default build uses bounded storage for
arithmetic, math, parsing and writing to a formatter. With `alloc`, the
[large radian reducer](SUPPORT.md#large-radian-arguments) uses a 647 KiB
read-only table and can use temporary heap storage for extra precision. A caller
that collects the output into a `String` also needs an allocator.

For fixed-width arithmetic, use the default build. For decimal256 streaming
sums and products without an allocator, use `SparseSum` and `SparseDot`
with bounded capacity, or `BorrowedSum` and `BorrowedDot` with full-range
caller storage. With `alloc`, `ExactSum` and `ExactDot` for decimal96,
decimal128 and decimal256 start inline and grow onto the heap for widely
separated exponents. See [resource bounds](SUPPORT.md#decimal256-resource-bounds).

```toml
[dependencies]
numkit = { git = "https://github.com/ericlagergren/numkit" }
```

Enable `alloc` to use `Decimal` and `Context` in a `no_std` build with an
allocator. Enable `std` for the standard library and everything in `alloc`.
Use `serde` to serialize any numeric type as a string or, in binary formats, as bytes. The optional
`num-traits` feature supplies floating identities, signs and fused
multiply-add, bounds for each fixed-width format and primitive conversions.
Each other integration has a feature named after its package.
[SUPPORT.md](SUPPORT.md#integrations) lists them.
Cargo combines features across dependencies. Check `cargo tree -e features`
if another dependency enables `alloc` in an embedded build.

With `alloc`, import `numkit::{BigInt, BigUint}` to use the same integer
types as `Decimal` and `Context`. Code that passes integers from a direct
`num-bigint` dependency must use version 0.5. Types from 0.4 are distinct.

For workloads that frequently decode DPD64, DPD96 or DPD128, the optional
`large-dpd-tables` feature replaces part of the multiply chain with two
additional lookup tables totaling 8 KiB. It works without `alloc` or `std`.
Compare `cargo bench --bench interchange` with the same command plus
`--features large-dpd-tables` on the target machine.

The `sqlx`, `diesel` and `postgres-types` features map NUMERIC columns. Use
`serde_json` for APIs that send [JSON numbers](SUPPORT.md#json-numbers) instead
of strings. The [integration table](SUPPORT.md#integrations) lists the others.

See the [operation matrix](SUPPORT.md) for the methods, traits, formats
and rounding behavior of each type.

The [BID](crates/numkit/src/bid/mod.rs) and [DPD](crates/numkit/src/dpd/mod.rs) types share the same
numeric API and arithmetic kernels. `d64` and `Bid64` name the
same type, and likewise at 32, 96, 128 and 256 bits. Choose the encoding used by
your data, or compare the [paired benchmarks](crates/comparison/interchange.md).
For equal widths, a single expression may mix the two encodings. The left
operand selects the result encoding. [Mixed benchmarks](crates/comparison/mixed.md)
measure the cost of explicit conversion and direct arithmetic.

Use [`Interval<T>`](crates/numkit/src/interval.rs) to keep finite lower and upper bounds
through a calculation. For example, dividing a dollar by three at a
two-place fixed scale gives `[0.33, 0.34]`.

## Types for calculations and collections

| Task | Type | Availability |
| --- | --- | --- |
| Use decimal floats as map keys, treating 1 and 1.00 as equal | [`Finite<T>`](crates/numkit/src/ordered.rs) | Default |
| Order decimal floats by sign, quantum and NaN diagnostics | [`Total<T>`](crates/numkit/src/ordered.rs) | Default |
| Track a center and an absolute error bound | [`Ball<T>`](crates/numkit/src/ball.rs) | Default |
| Evaluate a function and its first derivative together | [`Dual<T>`](crates/numkit/src/pairs.rs) | Default |
| Work with real and imaginary components | [`Complex<T>`](crates/numkit/src/pairs.rs) | Default |
| Reuse a slice of coefficients for evaluation and root finding | [`Polynomial`](crates/numkit/src/polynomial.rs) | Default |
| Choose the working precision of interval or ball arithmetic | `Interval<Decimal>`, `Ball<Decimal>` | `alloc` |
| Keep a real quadratic expression such as 1 + √2 exact | [`QuadraticSurd`](crates/numkit/src/surd.rs) | `alloc` |
| Request tighter decimal bounds on a lazy expression | [`Real`](crates/real/README.md) | Experimental `numkit-real` crate |

For example, a balance of 100 grows for two periods at rate `r`. Seed the
rate with a derivative of one to measure sensitivity to the rate.

```rust
use numkit::{Dual, d128, dec};
let rate = Dual::variable(dec!(0.05 as d128));
let growth = Dual::constant(d128::ONE) + rate;
let balance = Dual::constant(dec!(100 as d128)) * growth * growth;
assert_eq!(balance.value, dec!(110.25 as d128));
assert_eq!(balance.derivative, dec!(210 as d128));
```

See the [API guide](SUPPORT.md#composite-types) for arithmetic and equality rules.

## Try it

The first example uses the `alloc` feature. The next two use the default build.

```rust
use numkit::{Context, Decimal, Rounding, Status};

let mut cx = Context::new(40)?.with_rounding(Rounding::HalfEven);
let amount = "123.4500".parse::<Decimal>()?;
let share = cx.div(&amount, &Decimal::from(7));
assert!(cx.status().contains(Status::INEXACT));
let cents = cx.quantize(&share, 2);
assert_eq!(cents.to_string(), "17.64");
# Ok::<(), Box<dyn std::error::Error>>(())
```

```rust
use numkit::{Fixed64, Rounding};

type Cents = Fixed64<2>;
let subtotal: Cents = "39.90".parse()?;
let tax: Cents = "3.29".parse()?;
let total = subtotal.checked_add(tax)?;
assert_eq!(total.raw(), 4319);
let half = total.checked_div("2".parse()?, Rounding::HalfEven)?;
assert_eq!(half.to_string(), "21.60");
# Ok::<(), numkit::ConversionError>(())
```

```rust
use numkit::{Bid64, DotNetDecimal};

let x = "-7.50".parse::<Bid64>()?;
assert_eq!(x.to_dpd_bits(), 0xa230_0000_0000_03d0);
assert_eq!(Bid64::from_bits(x.to_bits()), x);
let y: DotNetDecimal = "-12.340".parse()?;
assert_eq!(y.to_bits(), [12340, 0, 0, 0x8003_0000]);
# Ok::<(), Box<dyn std::error::Error>>(())
```

Write constants with [`dec!`](SUPPORT.md#decimal-literals). A literal that does
not fit exactly is a compile error.

```rust
use numkit::{Fixed64, Grouping, dec};

type Cents = Fixed64<2>;
const FEE: Cents = dec!(1_250.00 as Cents);

let mut shares = [Cents::ZERO; 3];
FEE.allocate_into(&[50u32, 30, 20], &mut shares)?;
assert_eq!(shares, [dec!(625 as Cents), dec!(375 as Cents), dec!(250 as Cents)]);
assert_eq!(Grouping::COMMA.display(&FEE).to_string(), "1,250.00");
# Ok::<(), numkit::ConversionError>(())
```

## Runnable examples

[Check U.S. Treasury bill auctions](crates/numkit/examples/README.md#audit-treasury-bill-auctions)
or [revalue foreign invoices using ECB rates](crates/numkit/examples/README.md#close-foreign-receivables-in-euros).
Both examples include public data and run offline.

```sh
cargo run --features alloc --example treasury_bills
cargo run --example fx_close
```

For metered billing and clock drift, see the [other batch reports](crates/numkit/examples/README.md#other-batch-reports).
Run these from the repository root with the included sample data.

```sh
cargo run --example usage_invoice
cargo run --features alloc --example clock_drift
```

For shorter examples, use the name in the first column with `cargo run --example`.

| Example | Features | What it demonstrates |
| --- | --- | --- |
| [`split_bill`](crates/numkit/examples/split_bill.rs) | default | Split $10 three ways and refund each person exactly what they paid. |
| [`loan`](crates/numkit/examples/loan.rs) | default | Round interest each month and reduce the final payment to clear the balance. |
| [`vwap`](crates/numkit/examples/vwap.rs) | default | Compute a volume-weighted average price from fractional fills, rounding once for the report. |
| [`dotnet`](crates/numkit/examples/dotnet.rs) | default | Import `System.Decimal` words into fixed cents, accepting −12.340 and rejecting −12.345. |
| [`calibration`](crates/numkit/examples/calibration.rs) | default | Decode a DPD sensor reading and use BID fused multiply-add to recover a signal lost to intermediate rounding. |
| [`toolpath`](crates/numkit/examples/toolpath.rs) | default | Measure a 3D move with the same generic function for `Fixed64<4>` and `Bid64`. |
| [`amount`](crates/numkit/examples/amount.rs) | `alloc` | Calculate tax on the subtotal with `Decimal` and store the total in cents. |
| [`json_import`](crates/numkit/examples/json_import.rs) | `alloc` | Prepare nullable JSON values for PostgreSQL `NUMERIC(20, 2)` and trap inexact conversions. |
| [`rotation`](crates/numkit/examples/rotation.rs) | `alloc` | Generate sine and cosine to 50 decimal places for a 15-degree rotation. |

```sh
cargo run --example split_bill
cargo run --features alloc --example json_import
cargo test --features alloc --examples
```

## Checked expressions

With `alloc`, use `Context::eval` to apply the same precision and rounding
to each operator and check the trap mask on return. In this example the
discount rate is in percentage points. The price is per 100 of face value.

```rust
use numkit::{Context, Decimal, Fixed64, Rounding, Status};

let mut cx = Context::new(50)?
    .with_rounding(Rounding::HalfUp)
    .with_traps(!(Status::INEXACT | Status::ROUNDED));
let par = Decimal::from(100);
let discount_pct = Fixed64::<6>::from_raw(4_250_000);
let days = 91;
let price = cx.eval(|d| (d(&par) - d(&discount_pct) * days / 360).quantize(6))?;
assert_eq!(price.to_string(), "98.925694");
# Ok::<(), Box<dyn std::error::Error>>(())
```

The closure binds borrowed operands to this evaluation. The `?` propagates
only traps raised in that expression. All conditions remain available
through `cx.status()`. A fresh `Context::new` has no traps enabled. For
multi-result blocks, both `Context` and `InterchangeContext` provide
`checked`. The latter runs without an allocator.

Use `eval_with` to name the operands once. It accepts tuples of up to
twelve references, arrays of references of any length and user-defined
types that implement `EvalInputs`.

```rust
use numkit::{Context, Decimal, Rounding};

let mut cx = Context::new(2)?.with_rounding(Rounding::HalfUp);
let (one, eight, two) = (Decimal::ONE, Decimal::from(8), Decimal::from(2));
let result = cx.eval_with((&one, &eight, &two), |(a, b, c)| a / b * c)?;
assert_eq!(result.to_string(), "0.26");
# Ok::<(), Box<dyn std::error::Error>>(())
```

## Generic arithmetic

Choose a bound for the operations the algorithm needs. For example,
`DecimalArithmetic` covers addition through fused multiply-add,
`DecimalRoots` covers square roots, cube roots and norms, and `DecimalTrig`
covers trigonometry. The umbrella bound `T: DecimalMath` still includes
all common operations. To call a method on a concrete type, import the
trait that defines it. See the [trait reference](SUPPORT.md#shared-arithmetic)
for the full list.

```rust
use numkit::{Context, ConversionError, Decimal, DecimalArithmetic, Fixed64, d64};

fn squared<T: DecimalArithmetic>(x: &T) -> Result<T, ConversionError> {
    x.try_mul(x)
}

let a = Fixed64::<2>::from_raw(125);
let b = "2.5".parse::<d64>()?;
assert_eq!(squared(&a)?.raw(), 156);
assert_eq!(squared(&b)?.to_string(), "6.25");

let mut ctx = Context::DECIMAL128;
assert_eq!(ctx.add(&a, &b), Decimal::new(375, 2));
# Ok::<(), Box<dyn std::error::Error>>(())
```

Import `DecimalConvert` and use `T::try_from_exact(&x)` to require an exact
result or `T::try_from_rounded(&x, mode)` to round once to the destination.
The following works with default features.

```rust
use numkit::{Bid64, DecimalConvert, Dpd64, Fixed64, Rounding};

let unit_price = "1.245".parse::<Bid64>()?;
let units = "3".parse::<Dpd64>()?;
let subtotal: Bid64 = unit_price * units;
let cents = Fixed64::<2>::try_from_rounded(&subtotal, Rounding::HalfEven)?;
assert_eq!(cents.raw(), 374);
# Ok::<(), Box<dyn std::error::Error>>(())
```

For mixed operands, `Context` accepts `DecimalOperand` for add, sub, mul, div,
rem, fma and the mathematical functions. Inputs expand exactly. A borrowed
`Decimal` keeps its existing coefficient. Results are `Decimal` at the
chosen precision. Give parsed inputs a type when inference is ambiguous.

The floating types implement owned and borrowed arithmetic, assignment,
`Sum` and `Product`. Fixed-point arithmetic uses checked methods because
overflow and division by zero need an error channel.

The generic API dispatches to the implementation for each type.
IEEE arithmetic decodes the interchange
fields and rounds directly to the destination format. Fixed-point products
and fused sums use bounded integer intermediates. The elementary functions
start with a [narrow binary kernel](crates/comparison/elementary.md) and an error bound. If
the bound leaves the rounding open, they continue in
a workspace with 128 fractional digits and a separate decimal exponent.
Guard digits do not guarantee correct rounding for transcendental functions.
`Dpd<T>` compares raw bits. Use `.numeric()` for arithmetic in DPD.

Concrete bounded types support `try_pow`, `try_powi` and `try_log` in constant
expressions, including their directed variants. All bounded types also support
`try_exp`, `try_exp2`, `try_exp_m1`, `try_ln`, `try_ln_1p`, `try_log2` and
`try_log10`, the six hyperbolic functions, and inverse trig. IEEE methods
such as `exp_round` and `asin_round` keep their interval checks and status
flags. The two-argument `atan2` and `try_atan2` accept the same type in
constant expressions. Mixed-encoding `atan2_round` uses a runtime trait.
The half-turn methods `try_sin_pi` and `try_cos_pi` are const on all bounded
formats. The same holds for `try_sin`, `try_cos`, `try_tan`, `try_sin_cos`
and their IEEE and directed counterparts in the default build. With `alloc`
enabled, `Bid256`, `Dpd256`, `Scaled96`, `Scaled128` and `Scaled256` use
runtime radian methods to preserve adaptive reduction for large exponents.
Cargo feature unification can enable this path through another dependency.

For constant evaluation on bounded types use `const_try_erf`,
`const_try_erfc` and `try_gamma`. At runtime, `try_erf` and `try_erfc` use
a specialized Gaussian tail divider. For magnitudes in `[10, 64)`, the
runtime path tries two shorter continued fractions. It accepts the result
only when their integer denominators agree exactly. Otherwise it uses the
same full depth as const evaluation. Large constant tables can be expensive
to compile.
Trait calls and arbitrary-precision operations run at runtime.

```rust
use numkit::{ConversionError, Fixed64, Rounding};

type F = Fixed64<4>;
const TWO: F = F::from_raw(20_000);
const LN2: Result<F, ConversionError> = TWO.try_ln_round(Rounding::Ceiling);
assert_eq!(LN2?.raw(), 6_932);
# Ok::<(), ConversionError>(())
```

## Exact rational arithmetic

Use `Rational32`, `Rational64`, `Rational128` or `Rational256` to retain
fractions such as 1/3 across multiple operations. The suffix counts bits
per component. The numerator is signed and the denominator is unsigned.
These types use only core. With `alloc`, `Rational` promotes either component
independently when it exceeds 128 magnitude bits.

For example, divide a charge into thirds and compute the price of two
shares before rounding to cents.

```rust
use numkit::{Fixed64, Rational64, Rounding, Status};

type Cents = Fixed64<2>;
let charge = Cents::from_raw(100).to_rational()?;
let ratio = Rational64::new(2, 3)?.widen();
let amount = charge.checked_mul(ratio)?;
let (due, flags) = Cents::from_rational_round(amount, Rounding::HalfEven)?;
assert_eq!(due.raw(), 67);
assert!(flags.contains(Status::INEXACT));
# Ok::<(), numkit::ConversionError>(())
```

Exact operations never approximate on overflow. Fixed-width arithmetic
checks the reduced result. Use `RationalContext` for explicit approximation
with separate bit budgets for numerator magnitude and denominator.
`limit_denominator` minimizes absolute error under a denominator cap.
`simplest_between` minimizes the denominator inside a closed interval.

With `alloc`, use `Rational::to_decimal_scale(scale, mode)` for a fixed
number of places. It rounds once and returns the decimal and status flags.
Converting to a limited number of significant digits first can change the
answer at a midpoint. Use `decimal_places()` to find the length of the
nonrepeating prefix and whether the expansion terminates. `Rational`
also supports `Sum` and `Product` over owned and borrowed values. All five
widths use the same [Serde format](SUPPORT.md#rational-serialization).

For a bounded destination and an arbitrary-precision `Rational`, use
`from_big_rational_round` or `from_big_rational_exact`. All 21 bounded
types support these conversions with `alloc`.

```rust
use numkit::{Fixed64, Rational, Rounding, Status};

type Cents = Fixed64<2>;
let share = Rational::new(2, 3)?;
let (amount, flags) = Cents::from_big_rational_round(&share, Rounding::HalfEven)?;
assert_eq!(amount.raw(), 67);
assert!(flags.contains(Status::INEXACT));
assert!(Cents::from_big_rational_exact(&share).is_err());
# Ok::<(), numkit::ConversionError>(())
```

The canonical zero is 0/1. Conversion preserves numerical value and drops
decimal scale and the sign of zero. Bounded decimal inputs have the same
expansion limits as `to_ratio`. The signed continued fraction iterator can
reject a `Rational256` denominator above the signed maximum. The unsigned
approximation methods support the full range.

## Rational approximations

Recover a short ratio from a measured decimal, for example when choosing
a gear ratio with a limited denominator.

```rust
use numkit::{Fixed256, d64};

let x = "3.141592653589793".parse::<d64>()?;
let int = Fixed256::<0>::from_i128;
assert!(x.continued_fraction()?.take(4).eq([3, 7, 15, 1].map(int)));
assert_eq!(x.convergents()?.nth(3), Some((int(355), int(113))));
assert_eq!(x.limit_denominator(100)?, (int(311), int(99)));
# Ok::<(), Box<dyn std::error::Error>>(())
```

The nearest fraction under a cap can be an intermediate fraction such
as 311/99. Equal errors favor the smaller denominator, then the smaller
numerator. Bounded formats use signed `Fixed256<0>` integers and support
constant evaluation. Exact expansions have the same limits as `to_ratio`.
With `alloc`, `Decimal` uses `BigInt` terms and `(BigInt, BigUint)` ratios.
For generalized continued fractions supplied as a sequence of terms, use
`Context::wallis` or `Context::lentz` with an iteration limit.

## Polynomial evaluation

Pass coefficients in descending order. For example, the calibration
curve `2x² − 3x + 1` at `x = 1.5` has value 1 and slope 3.

```rust
use numkit::{DecimalPolynomial, d64};

let x = "1.5".parse::<d64>()?;
let c = ["2".parse()?, "-3".parse()?, d64::ONE];
let (value, slope) = x.try_polyval_with_derivative(&c)?;
assert_eq!((value, slope), (d64::ONE, "3".parse()?));
# Ok::<(), Box<dyn std::error::Error>>(())
```

Use `try_polyval` to skip the derivative. Each Horner step rounds its
fused multiply-add once. For sticky flags and a chosen rounding mode, use
`InterchangeContext::polyval` or `Context::polyval`.

### Real roots

`T::try_polyroot(&coefficients, lower, upper, limit)` returns a closed
bracket, an iteration count and a stopping reason. The endpoints must
bracket a sign change or include an exact root. An inconclusive interval
sign leaves the last valid bracket intact. Use `RootStop::Exact` to
distinguish a proved zero from a narrow bracket.

## Integrating samples

Use `T::try_integrate(&samples, step, Quadrature::Simpson)` for an odd
number of equally spaced samples, or `Quadrature::Trapezoid` for any
count of at least two. A negative step reverses orientation. Only the
weighted sum times the step divided by the rule divisor is rounded.
Quadrature error depends on the function and grid.

## Linear interpolation

`x.try_interpolate(&a, &b)` evaluates the line through two coordinate
pairs, including extrapolation. For repeated lookups on an irregular
grid, `LinearTable::new(&points)` validates a borrowed slice once.
`table.at(&x)` uses binary search and rejects points outside its domain.

## Gaussian error functions

`try_erf` and `try_erfc` use a power series near the origin and a
backwards continued fraction in the positive tail. For small Gaussian
tail probabilities use `try_erfc` directly. Both are guard-digit
approximations. `Context::erf` and `Context::erfc` use the selected
precision and record conditions.

## Real gamma

`x.try_gamma()` and `Context::gamma` support positive arguments and
negative nonintegers. Small positive integers use exact factorials.
Other values use recurrence, reflection and a shifted Stirling expansion
with guard digits. Negative integers are poles. The arbitrary-precision
series path supports up to 4096 requested digits because the coefficient
workspace grows quadratically. Correct rounding is not guaranteed.

## Semantics

- Parsing a `Decimal` preserves trailing zeros, signed zeros and NaN diagnostics.
  `Decimal::new(123, 2)` is 1.23. Its exponent is −2.
- `Decimal` addition, subtraction, multiplication, remainder and fused
  multiply-add use exact arithmetic within resource limits. Division and
  generic elementary functions retain the 16-digit default. Use a mutable
  `Context` for explicit precision, flags and exponent limits.
- `Context::UNLIMITED` requests exact basic arithmetic within resource limits.
  A nonterminating quotient produces NaN and raises `INVALID_OPERATION`.
  Use a finite context for transcendental functions.
- `Context::DECIMAL32`, `DECIMAL64`, `DECIMAL96`, `DECIMAL128` and `DECIMAL256` apply interchange
  clamping. Use `with_clamp(false)` for wider quantum bounds. Flags accumulate
  until `clear_status()`. Set the trap mask and call `check()?` at the desired
  boundary. There is no process-global environment.
- `Decimal` and IEEE types implement partial ordering. NaNs are unordered.
  `total_cmp` distinguishes negative zero, quantum, NaN kind and payload.
- `to_bits()` returns the original word, including redundant bits. Use
  `to_bid_bits()` or `to_dpd_bits()` for canonical interchange, and
  `to_be_bytes()` or `to_le_bytes()` to specify byte order. Use
  `Bid64::from(x)` to convert a `Dpd64` value to BID and `Dpd64::from(y)`
  for the reverse conversion.
- Fixed-point types use checked methods returning `Result`. Only
  `DotNetDecimal` also has operators, which panic on overflow. Parsing rejects
  inexact conversions. Multiplication and division take a rounding direction.
  `DotNetDecimal` rounds to nearest even at the finest fitting scale when an
  arithmetic result needs rounding. Its layout follows
  [Decimal.GetBits](https://learn.microsoft.com/dotnet/api/System.Decimal.GetBits).
- `From<f64>` preserves the exact binary value. Parse `"0.1"` to express
  one tenth. `to_f64()` returns a binary64 and an exactness bit.
- The optional `serde` feature reads and writes decimal values as strings in
  human-readable formats and as [bytes](SUPPORT.md#serde-representation) elsewhere.
  `Decimal::from_json` reads a raw JSON number, quoted decimal or null exactly.
  The `std` feature enables standard-library support in integer dependencies.

## Rounding once

A sum of rounded products can lose a cent even when the final result fits.
For two products, use `checked_mul_add_mul`. For a stream of products,
use [`ExactDot`](SUPPORT.md#streaming-accumulation).

```rust
use numkit::{ConversionError, ExactDot, Fixed64, Rounding};

type Cents = Fixed64<2>;
let x = Cents::from_raw(5);
let y = Cents::from_raw(10);
let mode = Rounding::HalfEven;
assert_eq!(x.checked_mul(y, mode)?, Cents::ZERO);
let mut dot = ExactDot::<Cents>::new();
dot.add_product(x, y)?;
dot.add_product(x, y)?;
assert_eq!(dot.finish_round::<2>(mode)?.raw(), 1);
# Ok::<(), ConversionError>(())
```

For a slice, `mean`, `weighted_mean` and the [norms](SUPPORT.md#finite-slice-reductions)
round only the final result. All numeric types provide these operations.

## Limits

`Context::new` accepts 1 through `MAX_PRECISION` (10,000,000) significant
digits. It defaults to half-even rounding, no traps and adjusted exponent
bounds of ±999,999,999,999,999,999. Use trusted precision settings. Some
operations allocate space for every requested digit. The same digit limit
applies to `Context::UNLIMITED`, bounded conversions and binary serialization
of `Decimal`.

Transcendental calculations use an integer workspace capped at 100,000
decimal places including guard digits and argument reduction. Exceeding
that workspace raises `INSUFFICIENT_STORAGE`. Set narrower application
limits for untrusted inputs.

The work of a rounded operation follows its precision and the digits supplied,
not the distance between exponents. An exact result has to hold every digit in
between. The operator `+` turns `1e9999990 + 1` into ten million digits, so
bound the exponents of untrusted operands or use a `Context`. A weighted mean
still expands the exact sum of its weights.

The guard-digit algorithms for exponentials, logarithms, powers and trig have
no general proof of correct rounding. Supply a term limit for continued fractions
whose convergence is uncertain.

`Context` implements every operation of the [General Decimal Arithmetic
specification](SUPPORT.md#general-decimal-arithmetic), as does
`InterchangeContext` for the IEEE words with a few listed exceptions. The
fixed-point types, including `DotNetDecimal`, are outside that specification.

The default operations use extended arithmetic. For the older simplified
dialect use `Context::parse_simplified` and `Context::simplified`. For example,
`ctx.simplified(Simplified::Sub(&x, &y))` rounds operands first and measures
precision from their original leading position, including after cancellation.
See the [GDA results](VERIFICATION.md#simplified-arithmetic) for one conflicting
reference value and its exact rounding check.

## Development

The [feature roadmap](docs/roadmap/README.md) tracks upcoming work and its tests.

Cargo commands at the workspace root default to [`numkit`](crates/numkit).
The [`numkit-real`](crates/real) crate provides experimental real expressions.
[`numkit-comparison`](crates/comparison) keeps benchmark dependencies out of
the library's dependency graph. Use `cargo test --locked --workspace` to
test all three packages.

Use stable Rust for builds. The formatter uses the nightly version
in `rust-nightly.txt` for crate-level import grouping. The linter uses the
stable version in `rust-lint.txt`.

```sh
rustup toolchain install "$(cat rust-nightly.txt)" --profile minimal --component rustfmt
tools/fmt.sh --check
rustup toolchain install "$(cat rust-lint.txt)" --profile minimal --component clippy --target wasm32-unknown-unknown
tools/lint.sh
python3 tools/links.py
```

```sh
cargo test --locked --all-features
cargo test --locked
cargo test --locked --features alloc
cargo bench --bench fixed
cargo bench --features alloc --bench fast_elementary
cargo bench --bench interchange
cargo run --features alloc --example amount
cargo bench --features alloc --bench decimal
cargo doc --no-deps --all-features --open
```

See the [before and after measurements](crates/comparison/traits.md),
[elementary function timings](crates/comparison/elementary.md) and
[fixed-width allocation checks](crates/comparison/fixed.md).
The [verification guide](VERIFICATION.md) covers external vectors, reference
comparisons and [benchmarks](crates/comparison/README.md). The [proof guide](proofs/README.md) describes
the Kani, Verus and Lean checks and their limits. License is BSD-3-Clause. See [LICENSE](LICENSE).
