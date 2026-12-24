# Reference

This page covers what each type can hold, which features to enable, and the
limits to know about. For individual methods, run
`cargo doc --all-features --open`. New here? Start with the [README](README.md).

- [Types](#types)
- [Operations](#operations)
- [Rounding and errors](#rounding-and-errors)
- [Sums, products and averages](#sums-products-and-averages)
- [Text and literals](#text-and-literals)
- [Fractions and intervals](#fractions-and-intervals)
- [Constants](#constants)
- [Cargo features](#cargo-features)
- [Data formats](#data-formats)
- [Decimal and Context](#decimal-and-context)
- [General Decimal Arithmetic](#general-decimal-arithmetic)
- [Accuracy](#accuracy)
- [Memory and limits](#memory-and-limits)

## Types

### Fixed point

These store an integer and the position of the decimal point. They have no NaN
or infinity, and all of them implement `Eq`, `Ord` and `Hash`.

| Type | Bytes | Digits | Decimal places |
| --- | ---: | ---: | --- |
| `Fixed32<S>` | 4 | 9 | `S`, part of the type |
| `Fixed64<S>` | 8 | 18 | `S` |
| `Fixed96<S>` | 12 | 28 | `S` |
| `Fixed128<S>` | 16 | 38 | `S` |
| `Fixed256<S>` | 32 | 76 | `S` |
| `Numeric<P, S>` | 1 to 32 | `P`, up to 76 | `S` |
| `Compact64` | 8 | 16 | Stored with each value, −128 to 127 |
| `Scaled96` | 16 | 28 | Stored with each value, any `i32` |
| `Scaled128` | 20 | 38 | Stored with each value, any `i32` |
| `Scaled256` | 36 | 76 | Stored with each value, any `i32` |
| `DotNetDecimal` | 16 | 28 | Stored with each value, 0 to 28 |

Digits are the number that always fit. `Numeric` enforces its limit, while the
others can hold a few larger values. A negative scale stores multiples of a
power of ten, so `Fixed64<-3>` counts thousands.

Code that is generic over the precision of `Numeric` needs the bound
`where (): NumericPrecision<P>`.

### Floating point

| Type | Bytes | Digits | Largest exponent |
| --- | ---: | ---: | ---: |
| `d32`, `Dpd32` | 4 | 7 | 96 |
| `d64`, `Dpd64` | 8 | 16 | 384 |
| `d96`, `Dpd96` | 12 | 25 | 1,536 |
| `d128`, `Dpd128` | 16 | 34 | 6,144 |
| `d256`, `Dpd256` | 32 | 70 | 1,572,864 |

IEEE 754 defines two encodings of the same numbers. BID is the default, and
`d64` is a short name for `Bid64`. Choose DPD if your data already uses it. The
two can be mixed in one expression, and the left operand decides the encoding
of the result.

These types keep trailing zeros, so `1.0` and `1.00` print differently but
compare equal. Because of NaN they implement only `PartialEq` and `PartialOrd`.
Use `total_cmp` for sorting.

`to_bits` returns the stored bits. Use `to_bid_bits` or `to_dpd_bits` to
exchange values with other software, and `to_be_bytes` or `to_le_bytes` to
fix the byte order. `Dpd<T>` holds raw DPD bits without interpreting them. Call
`numeric()` to calculate with one.

### Arbitrary precision

`Decimal` holds any number of digits and grows onto the heap when a value has
more than about 38. It also has signed zeros, infinities and NaNs. It
requires `alloc`. See [Decimal and Context](#decimal-and-context).

## Operations

Method names tell you what happens to the result.

| Form | Found on | Behavior |
| --- | --- | --- |
| `a + b` | Floating types, `Decimal`, `DotNetDecimal` | Rounds half to even if needed. `Decimal` is exact except for `/` |
| `checked_mul(b, mode)` | Fixed point | Returns an error on overflow or division by zero |
| `mul_round(b, mode)` | `Bid*` and `Dpd*` | Returns the value and its [status flags](#rounding-and-errors) |
| `try_mul(&b)` | Every type, through a trait | Rounds half to even. For generic code |
| `..._exact` | Many types | Returns an error instead of rounding |
| `checked_mul_to(b, mode)` | `Fixed*` and `Numeric` | Rounds once, straight to another scale |

`DotNetDecimal` differs slightly. Its `checked_mul` rounds half to even, and
`checked_mul_round` takes a mode.

`DecimalMath` includes all the operations below. Bound a generic function by
one of the smaller traits if that is all it needs.

| Trait | Operations |
| --- | --- |
| `DecimalArithmetic` | Add, subtract, multiply, divide, remainder, fused multiply-add |
| `DecimalRound` | Floor, ceiling, truncate, round to a number of places |
| `DecimalDivRem` | Integer division: truncating, floor, ceiling, Euclidean, nearest |
| `DecimalConvert` | Exact and rounded conversion from any other type |
| `DecimalFused` | `a×b ± c×d` with one rounding, and exact comparison of products |
| `DecimalRoots` | Square root, cube root, 2D and 3D length |
| `DecimalExp` | Powers, exponentials and logarithms |
| `DecimalTrig`, `DecimalHyperbolic` | Trigonometric and hyperbolic functions and their inverses |
| `DecimalSpecial` | Error function and gamma |
| `DecimalMean`, `DecimalWeightedMean`, `DecimalMoments`, `DecimalNorm` | Averages, variance, covariance, standard deviation, norms |
| `DecimalPolynomial`, `DecimalPolynomialRoot` | Polynomial evaluation, derivatives and roots |
| `DecimalInterpolate`, `DecimalQuadrature` | Linear interpolation, trapezoid and Simpson integration |
| `DecimalFraction` | Continued fractions and closest simple fractions |
| `DecimalClassify`, `DecimalInspect`, `DecimalDecompose`, `DecimalSpacing` | Sign, digits, exponent, parts and neighboring values |

`DecimalFixed`, `DecimalFloat`, `DecimalEncoding` and `DecimalInterchange` cover
operations that only make sense for some of the types.

For whole columns, methods such as `batch_mul` and `batch_parse_exact` read and
write slices. See the `batch` module.

## Rounding and errors

The default is `Rounding::HalfEven`, also called banker's rounding.

| Mode | 2.5 | −2.5 | Rounds |
| --- | ---: | ---: | --- |
| `HalfEven` | 2 | −2 | To nearest, ties to the even digit |
| `HalfUp` | 3 | −3 | To nearest, ties away from zero |
| `HalfDown` | 2 | −2 | To nearest, ties toward zero |
| `Up` | 3 | −3 | Away from zero |
| `Down` | 2 | −2 | Toward zero |
| `Ceiling` | 3 | −2 | Toward positive infinity |
| `Floor` | 2 | −3 | Toward negative infinity |
| `ZeroFiveUp` | 2 | −2 | Toward zero, unless the last digit would be 0 or 5 |

Fixed-point types report problems as a `ConversionError`. Floating types follow
IEEE 754 instead: overflow gives infinity, an invalid operation gives NaN, and
flags in `Status` say what happened. To collect flags over several operations,
use `InterchangeContext`, or `Context` for `Decimal`. Set traps to turn chosen
flags into errors:

```rust
use decimal::{InterchangeContext, Rounding, Status, d64};

let mut cx = InterchangeContext::new(Rounding::HalfEven);
cx.traps = Status::DIVISION_BY_ZERO;
let result = cx.checked(|cx| cx.div(d64::ONE, d64::ZERO));
assert_eq!(result, Err(Status::DIVISION_BY_ZERO));
```

## Sums, products and averages

Rounding every line of a calculation can change the total. These tools keep
the exact value and round once at the end.

| You have | Use |
| --- | --- |
| Two products | `checked_mul_add_mul` or `try_mul_add_mul` |
| A slice | `mean`, `weighted_mean`, `variance`, `std_dev` and the norms |
| A stream of values | `ExactSum` or `ExactDot` |
| A stream, for statistics | `ExactVariance` or `ExactCovariance` |

```rust
use decimal::{ConversionError, ExactDot, Fixed64, Rounding};

type Cents = Fixed64<2>;
let (price, quantity) = (Cents::from_raw(5), Cents::from_raw(10)); // 0.05 × 0.10

let mut total = ExactDot::<Cents>::new();
total.add_product(price, quantity)?;
total.add_product(price, quantity)?;

// Each product alone is half a cent, which rounds to zero.
assert_eq!(price.checked_mul(quantity, Rounding::HalfEven)?, Cents::ZERO);
assert_eq!(total.finish_round::<2>(Rounding::HalfEven)?.to_string(), "0.01");
# Ok::<(), ConversionError>(())
```

All of the streaming types have `merge`, so threads can work on separate parts.
`ExactSum` and `ExactDot` support the floating types, `Fixed*` and `Numeric`.
For `d256` without `alloc`, use one of the
[alternatives](#memory-and-limits).

To divide an amount into shares that add up to it exactly, use `allocate_into`
or `allocate_evenly` on `Fixed*` and `Numeric`.

## Text and literals

`dec!(1.50 as Fixed64<2>)` checks a literal at compile time. If the value does
not fit exactly, the build fails. `cargo check` might miss this, but
`cargo build` reports it.

| To parse | Use |
| --- | --- |
| Ordinary input | `parse`. Fixed-point types reject extra digits and floating types round |
| Input that must not be rounded | `parse_exact` |
| Input that must also keep its trailing zeros | `parse_quantum` |
| Input to round your way | `parse_round` |
| Text such as `1,234.56` | `Grouping::COMMA.parse`, or another style |

`Grouping` formats numbers too. For floating-point fields under Serde, add
`#[serde(deserialize_with = "decimal::deserialize_exact")]` to reject input
that would be rounded.

## Fractions and intervals

`Rational32`, `Rational64`, `Rational128` and `Rational256` hold exact
fractions, so dividing by three loses nothing. The number is the size of each
half in bits. With `alloc`, `Rational` has no fixed size.

```rust
use decimal::{ConversionError, Fixed64, Rational64, Rounding};

type Cents = Fixed64<2>;
let two_thirds = Rational64::new(2, 3)?.widen();
let share = Cents::from_raw(100).to_rational()?.checked_mul(two_thirds)?;
let (cents, _) = Cents::from_rational_round(share, Rounding::HalfEven)?;
assert_eq!(cents.to_string(), "0.67");
# Ok::<(), ConversionError>(())
```

`Interval<T>` tracks a lower and an upper bound through a calculation. For
example, a dollar divided by three becomes `[0.33, 0.34]`. It works with every
type except `Decimal`.

## Constants

Most methods on the fixed-width types are `const fn`. Operators and trait
methods cannot be, so use `checked_add` on a fixed-point type or `const_add` on
a floating type. Where the fast version of a method cannot be `const`, there is
another with the prefix `const_`, such as `const_parse_exact`.

```rust
use decimal::{ConversionError, Fixed64, Rounding};

const LN2: Result<Fixed64<4>, ConversionError> =
    Fixed64::<4>::from_raw(20_000).try_ln_round(Rounding::HalfEven);
assert_eq!(LN2?.to_string(), "0.6931");
# Ok::<(), ConversionError>(())
```

With `alloc`, `sin`, `cos` and `tan` in radians are not `const` for `d256`,
`Dpd256` and `Scaled*`.

## Cargo features

No features are on by default.

| Feature | Adds |
| --- | --- |
| `alloc` | `Decimal`, `Context` and `Rational`. Still `no_std` |
| `std` | Everything in `alloc`, and faster parsing on CPUs with AVX-512 |
| `serde` | [Serialization](#serde) for all numeric types |
| `serde_json` | [JSON numbers](#json-numbers) with every digit preserved. Enables `alloc` and `serde` |
| `sqlx`, `diesel`, `postgres-types` | [PostgreSQL](#postgresql) `NUMERIC` columns. Enable `std` |
| `num-traits` | Number traits for the floating types, and bounds and primitive conversions for the others |
| `rand` | Random floats in `[0, 1)`, and random ranges of `Fixed*` and `Numeric` |
| `arbitrary`, `proptest` | Test inputs that favor edge cases such as ties and subnormals |
| `bytemuck` | Casts between bytes and `Bid*`, `Dpd*`, `Fixed*` or `Compact64` |
| `ctutils` | Constant-time selection, and comparison of `Fixed*` and `Numeric` |
| `zeroize` | Clears fixed-width values from memory |
| `large-dpd-tables` | Faster decoding of `Dpd64`, `Dpd96` and `Dpd128` for 8 KiB of tables |

Some details:

- **Embedded builds:** another dependency can turn on `alloc`, because Cargo
  combines features. Run `cargo tree -e features` to check.
- **`alloc`:** `Decimal` accepts and returns the integers of `num-bigint` 0.5.
  They are available as `decimal::BigInt` and `decimal::BigUint`.
- **`std`:** without it, AVX-512 parsing has to be enabled at compile time with
  `-C target-cpu=x86-64-v4 -C target-feature=+avx512vbmi2`. Results are the
  same on every CPU.
- **`ctutils`:** nothing else in the crate runs in constant time.
- **`zeroize`:** this clears the value itself, not copies that arithmetic left
  behind. `Decimal` does not support it.

## Data formats

### Serde

Text formats such as JSON use a string, `"12.50"`. Binary formats use bytes.
Both keep trailing zeros, signed zeros and NaN payloads.

| Types | Bytes |
| --- | --- |
| `Bid*`, `Dpd*`, `Compact64`, `DotNetDecimal` | The stored bits, most significant byte first |
| `Fixed*`, `Numeric`, `Scaled*`, `Decimal` | Header, exponent, coefficient |

The types in the second row can read each other's bytes if the value fits.
The types in the first row must be read back as the type that wrote them.

<details>
<summary>Byte layout of the second row</summary>

All integers are big-endian and as short as possible, so zero takes no bytes.

| Part | Contents |
| --- | --- |
| Header, bits 0–3 | Number of exponent bytes |
| Header, bits 4–5 | 0 finite, 1 infinity, 2 quiet NaN, 3 signaling NaN |
| Header, bit 6 | Always zero |
| Header, bit 7 | Sign |
| Exponent | Two's complement |
| Coefficient | Unsigned. Holds the payload of a NaN |

For example, 123.45 as a `Fixed64<2>` is `01 fe 30 39`.

</details>

### JSON numbers

Strings are the default because many JSON parsers read a number as a binary
float. If an API needs numbers, enable `serde_json` and annotate the field.

| Field | Use |
| --- | --- |
| `T` | `#[serde(with = "decimal::json_number")]` |
| `Option<T>` | `#[serde(with = "decimal::json_number::option")]` |
| `Vec<T>` and other collections | `JsonNumber<T>` as the element type |

Avoid going through `serde_json::Value`, which stores numbers as `f64`.
`#[serde(flatten)]` and untagged enums have a similar problem. The
`json_number` module documentation explains the workaround.

### PostgreSQL

All numeric types can be used for `NUMERIC` parameters and columns. Conversions
never round. A value that does not fit is an error in both directions.

The macros of `sqlx` guess the Rust type, so name the one you want:

```sql
SELECT price AS "price: Fixed64<2>" FROM items
```

Without a driver, `PostgresNumeric` reads and writes the binary fields.

### Other formats

These need no features. You supply the buffer and handle nulls and framing.
Conversions are exact, or return an error.

| Format | Use |
| --- | --- |
| Arrow decimals, 4 to 32 bytes | `ArrowDecimal` |
| Parquet `DECIMAL` | `ParquetDecimal` |
| COBOL `COMP-3` and Db2 `DECIMAL` | `PackedDecimal` |
| CBOR decimal fractions | `read_cbor_decimal`, `write_cbor_decimal` |
| .NET `System.Decimal` | `DotNetDecimal::from_bits`, `to_bits` |

## Decimal and Context

`Decimal` parses every digit you give it. The operators `+`, `-`, `*` and `%`
are exact. `/` and functions such as `try_sqrt` keep 16 digits.

For anything else, create a `Context` with the number of digits you want. It can
also limit the exponent, round in any direction and record flags. The README has
[an example](README.md#choose-the-precision).

- `eval` and `eval_with` apply the context to an expression with ordinary
  operators. They return an error if the expression raises a trapped flag.
- `Context::new` starts with no traps. Without them, look at `status()` or call
  `check()` when you are done.
- Methods such as `cx.add(&a, &b)` accept any mix of numeric types and return a
  `Decimal`.
- `DECIMAL32`, `DECIMAL64`, `DECIMAL96`, `DECIMAL128` and `DECIMAL256` match the
  digits and exponents of the floating types.
- `UNLIMITED` never rounds. A quotient that never ends, such as 1/3, is an
  invalid operation and gives NaN.

## General Decimal Arithmetic

This section is for readers who need conformance to version 1.70 of the
[General Decimal Arithmetic specification](https://speleotrove.com/decimal/decarith.html)
(GDA), as in Python's `decimal` module.

| Types | Status |
| --- | --- |
| `Decimal` with `Context` | Every operation, condition and rounding mode |
| `Bid*` and `Dpd*` with `InterchangeContext` | The same, except for the operations below |
| Fixed point, including `DotNetDecimal` | Outside the specification |

For `Bid*` and `Dpd*`, these operations differ:

| Operation | Difference |
| --- | --- |
| power, to-engineering-string | Convert to `Decimal`. `try_pow` reports no conditions |
| square-root, exp, ln, log10 | Take a rounding mode. GDA always uses `Rounding::HalfEven` |
| ln and log10 of zero | Raise `DIVISION_BY_ZERO` as in IEEE 754. GDA raises nothing |
| `try_rem_near`, `scaleb` with an `i32` | Do not have the GDA limits. Use `InterchangeContext::rem_near` and `scaleb_like` |

GDA leaves some choices to the implementation. This crate makes the following.

- Traps are deferred. Operations always return the defined result, and `check`,
  `checked` or `eval` reports trapped conditions.
- Conversion syntax, division impossible, division undefined and invalid
  context each have a flag and also raise `INVALID_OPERATION`. Insufficient
  storage has its own flag only.
- `Context::BASIC` is the basic default context. `DECIMAL32`, `DECIMAL64` and
  `DECIMAL128` enable the same traps. Add `.with_traps(Status::EMPTY)` for the
  extended default contexts.
- `with_exponents` accepts unbalanced bounds, which GDA does not allow. Keep
  Emin within one of −Emax and Emax above five times the precision.
- `"1E+99999999999999999999".parse::<Decimal>()` is an error because an exact
  conversion has nothing to round to. `Context::parse` overflows as GDA requires.

The older simplified arithmetic is available through `Context::simplified` and
`Context::parse_simplified`. [Verification](VERIFICATION.md#gda) describes the
tests.

## Accuracy

Basic arithmetic, square and cube roots, sums and averages are **correctly
rounded**. You get the exact result, rounded once.

Exponentials, logarithms, trigonometry, gamma and the error function are
**approximations with extra internal digits**. A result very close to a rounding
boundary can be off in the last digit.

For an upper or lower bound, use `Ceiling` or `Floor` with methods such as
`exp_round`, `ln_round` and `sin_round` on `Bid*` and `Dpd*`. They compare an
error estimate with the rounding boundary, and raise `INSUFFICIENT_STORAGE`
if it is too close to call. The estimates are tested against MPFR but not
formally proved. Powers, `log` with a chosen base, gamma, the error function
and all fixed-point types do not have this check.

## Memory and limits

Fixed-width types never allocate for basic arithmetic, even with `alloc`.
Three operations depend on the feature:

| Operation | Without `alloc` | With `alloc` |
| --- | --- | --- |
| `sin`, `cos` and `tan` in radians of `d256`, `Dpd256` and `Scaled*` | An error above about 10³²⁷⁹⁰ | Any `d256` value. Adds a 647 KiB table to the program |
| `ExactSum` and `ExactDot` for `d256` and `Dpd256` | Not available. See below | Grow onto the heap if exponents are far apart |
| `ExactSum` and `ExactDot` for 96 and 128 bits | Always inline | The same as for `d256` |

To add up `d256` values without an allocator, use `SparseSum` or `SparseDot` if
the exponents are close together. `BorrowedSum` and `BorrowedDot` handle all
values, but need a buffer from you of 1.3 or 2.7 MiB.

`ExactVariance` and `ExactCovariance` never allocate. The default size fits
every type with a fixed scale. If exponents vary widely, increase the second
type parameter, or a push can fail with `ConversionError::Range`.

For `Decimal`:

| Limit | Value |
| --- | --- |
| Precision with `Context::new` | 10,000,000 digits |
| Precision with `Context::new_gda` | 999,999,999 digits. For trusted input only |
| Exponent | ±999,999,999,999,999,999 |
| Exponentials, logarithms and trigonometry | 100,000 decimal places, including internal digits |
| Gamma | 4,096 digits |

An operation that hits a limit raises `INSUFFICIENT_STORAGE`. High precision uses a lot of memory and time, so set lower
limits for input you do not trust. Exact operators have to write out every digit
between the largest and the smallest exponent. Use a `Context` to avoid that.
