# Rust and external systems

[Roadmap](README.md) · [Feature reference](../../SUPPORT.md#cargo-features) · [Rational kernels](ratios.md)

## E1 · Rational serialization and iterators

**Available.** [Serde](../../crates/numkit/src/rational/integrations.rs) uses reduced
fraction strings and one [binary format](../../SUPPORT.md#rational-serialization)
across the five widths. Bounded types use stack storage. Text normalizes
input while binary decoding rejects unreduced or nonminimal fields.
`Rational` supports owned and borrowed `Sum` and `Product`, including
the empty identities.

Run [integration tests](../../crates/numkit/tests/rational_integrations.rs) separately
with `serde`, `alloc` and both. Include cross-width fixtures and components
over 1,000 bits. Check the library alone with `serde` to isolate feature
requirements from development dependencies.

## E2 · Decimal input and recurring digits

**Available on `Rational`.** [Decimal parsing](../../crates/numkit/src/rational/text/decimal.rs)
has its own entry points so the fraction syntax remains stable.
`1.25e-3` gives 1/800 and `-0.1(6)` gives −1/6. `parse_decimal_with_limit`
bounds both total input digits and mantissa digits plus absolute exponent.
`MAX_PRECISION` caps work before constructing powers of ten.

`decimal_digits` streams the fractional part of the absolute value.
Limit recurring expansions with `take`. `to_repeating_decimal` follows
the first periodic remainder until it returns. It counts the leading
zero of `0.1(6)` toward the three-digit budget and returns `Range` if
the full answer cannot fit. [Tests](../../crates/numkit/tests/rational_text.rs) cover
long periods, invalid cycles, promoted inputs and exponent limits.

**Proposed.** Add bounded parsing with widened intermediates,
allocation-free digit streams and once-rounded fixed, scientific and
percentage displays. Compare signed minima and maximum denominators
with `Rational`.

## E3 · Literals and Rust traits

**Proposed.** Use [R2](ratios.md) for component access and width changes.
A literal such as `rat!(-2 / 3 as Rational64)` could call the const
constructor. Test reduction, signed minima, `no_std` and compile failures
for overflow and zero denominators. Fixed-point and rational operators now
satisfy the supertraits of `num_traits::Zero`, `One`, `Num` and `CheckedAdd`.
A scale that cannot represent one rules out `One`. Avoid overlapping
conversions. Compare
component extraction and serialization allocations across promotion.

## E4 · Ordered floating-point keys

**Available as [`Finite` and `Total`](../../crates/numkit/src/ordered.rs).** The first
rejects nonfinite values and treats 1 and 1.00 as equal. The second
uses representation order, including zero signs and NaN diagnostics.
[Key tests](../../crates/numkit/tests/ordered.rs) cover equality, order, hashes and
redundant encodings. Further integration checks should cover map lookups
and validation at any deserialization boundary.

## E5 · Databases and columns

**Proposed beyond [existing codecs](../../SUPPORT.md#interchange-with-other-systems).**

- Add optional MySQL DECIMAL through SQLx and Diesel. Put direct trait
  implementations with the type or use a local wrapper. Test real nullable
  columns, negative values, server limits, overflow and inexact scales
  alongside the PostgreSQL suite.
- Extend Arrow scalars to arrays at all four widths. Cover signed scales,
  validity bitmaps, slices, all-null input and row errors. Compare with
  scalar conversion and measure complete columns including allocation.
- After array tests, build DataFusion functions and Polars expressions.
  Pin compatible versions and check result metadata, nulls, grouping and
  overflow in queries.

## E6 · Arrays and archives

**Proposed after E1.** Start ndarray and nalgebra support with checked
elementwise operations and exact dot products where available. Exercise
strided views, shape mismatches, cancellation and upstream bounds. Use
opt-in implementations or wrappers for Borsh, rkyv and Schemars. Test
archived invariants, corrupt inputs, golden bytes and JSON schema
examples. Keep private heap layouts out of wire contracts.

## E7 · Python

**Proposed after E1, R2 and R3.** Isolate PyO3 in an extension. Exchange
integer components with `fractions.Fraction` and tuples with
`decimal.Decimal`. Preserve shared metadata and expose precision,
rounding and flags. Test signed zero, NaNs, large components and inexact
traps in both directions. Import the built wheel in a clean environment.

## E8 · Trait coverage

**Proposed.** The scalar decimals have most integrations. The types built
on them do not.

| Traits | Missing on | What to check |
| --- | --- | --- |
| Serde | `Interval`, `Ball`, `Complex`, `Dual`, `Finite`, `Total`, `QuadraticSurd`, `Status`, `Rounding`, `Context` | Revalidate on input: ordered endpoints, nonnegative radius, finite keys and context limits. Fix the binary layout before release. |
| `arbitrary`, `proptest`, `rand` | All five rational widths. The first two also on intervals and pairs | Generate reduced fractions with wide, shared and extreme components. Define the distribution before adding `rand`. |
| `From` between word widths | Every widening BID and DPD pair, such as `d64` to `d128` | Keep the quantum, zero sign and NaN diagnostics. Leave narrowing to `DecimalConvert`. |
| `Display` | `Complex` | Agree with a parser before fixing the format. |

`num-traits` for rationals belongs to E3.

## E9 · Conversions with Rust numbers

**Proposed.** Bounded decimals need the `num-traits` feature to convert
`f32` and `f64`, apart from `DotNetDecimal::from_f64_digits`. Add
core-only conversions that report exactness and take a rounding mode.
Distinguish the exact binary value from its shortest decimal, as
[R5](ratios.md) does for fractions.

Offer optional conversions with `rust_decimal` and `bigdecimal` to ease
migration. `rust_decimal` shares the 96-bit coefficient and 0 to 28 scale of
`DotNetDecimal`, so that pair should be exact both ways. Test extreme
coefficients, every scale, negative zero and `bigdecimal` exponents beyond
the destination.
