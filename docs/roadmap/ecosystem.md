# Rational I/O and Rust integrations

The Rust integration workstream owns E1–E7. E1 includes [the implementation](../../src/rational/integrations.rs)
and [regression tests](../../tests/rational_integrations.rs). The remaining APIs
are proposals.

## E1 · Preserve exact ratios across I/O and iterator reductions

- The existing Serde visitor delegates to rational `Display`, `FromStr` and
  the shared binary format in `src/rational/integrations.rs`. Bounded values
  use stack storage. Normalization on text input preserves the value.
  Binary decoders reject nonminimal, unreduced or out-of-range values.
- `Rational` supports owned and borrowed `Sum` and `Product` with the usual
  empty identities. Keep bounded reductions fallible in the arithmetic API.
- Run `cargo test --locked --test rational_integrations` separately with
  `--features serde`, `--features alloc` and `--features alloc,serde`. Check
  same-value encodings across widths and round trips beyond 1,000 bits.
  Check `cargo check --locked --lib --no-default-features --features serde`
  separately so dev dependencies cannot mask a dependency on allocation.

## E2 · Decimal input, repeating digits and display

Use [R1](ratios.md) for `decimal_places` and signed-scale conversion.
Split into three reviews.

1. Add `parse_decimal` to the rational types. Keep `FromStr` and Serde's
   existing integer or fraction grammar stable. Parse a sign, integer part,
   fractional suffix, optional parenthesized repetend and signed exponent.
   For digits `A.B(C)` with lengths b and c, add
   `C / ((10^c - 1) × 10^b)` to `A.B`, then apply sign and exponent.
   Cap input digits and expansion work before exponentiation. Reject empty
   cycles and unmatched delimiters. Test `1.25e-3`, `0.(9)`, `-0.1(6)`,
   leading zeros in the cycle and oversized exponents.
2. Implement a lazy decimal digit iterator over a remainder. After the
   nonrepeating prefix, compare with the first periodic remainder to mark
   a full cycle using constant additional state. Use widened temporaries
   for bounded division. Test denominator maxima, exact integers and
   agreement with integer long division. Keep the sign separate.
3. Provide a repeating display adapter with explicit maximum work and
   output digits. Return a limit error if the period cannot be completed.
   Keep ordinary `Display` as the canonical ratio. Add fixed, scientific
   and percent adapters with explicit rounding. Round once from the ratio.
   Require round trips through the exact grammar for all small signed
   fractions and exercise the limit with a long period such as `1/100019`.

## E3 · Rust literals, traits and component access

Can start after E1. Use the R2 kernels for infallible widening via `From`
and checked narrowing via `TryFrom`. Avoid overlapping blanket impls.

- Start `rat!` with the form `rat!(-2 / 3 as Rational64)` using the const
  constructors. Add compile-fail tests for zero denominators and overflow,
  plus signed minima, reduction and `no_std` use. Keep arbitrary precision
  literals within the supported const constructor range.
- Implement optional `num_traits::Zero` and `One` for `Rational`. Check
  supertraits individually. For bounded types keep checked arithmetic
  explicit where a trait would require infallible operators. Verify generic
  sums, products and conversions on small and promoted operands.
- Reuse the R2 component view in binary serialization. Add owned `into_parts`
  extraction. Keep storage variants private and measure allocations across
  promotion thresholds against a cloning baseline.

## E4 · Ordered and finite wrappers

Independent of the rational changes. Prototype `OrderedDecimal<T>` for
floating decimals using `total_cmp` equality, and `FiniteDecimal<T>` with
checked construction and numerical equality. Match hashing to the chosen
equality. Explicitly cover cohorts (`1`, `1.00`), both zeros, infinities,
NaN sign and payload, and redundant DPD encodings. Validate finite values on
deserialization. Check transitivity, equal hashes for equal keys, and
`HashMap` and `BTreeMap` lookup. Do not change the underlying IEEE traits.

## E5 · Database and columnar data

Can start alongside E2–E4. Use separate integration tests for each backend.

- Add MySQL DECIMAL support for SQLx and Diesel. A direct implementation of
  a driver trait on a decimal type belongs in the crate defining that type
  under an optional feature. An adapter crate must use a local wrapper to
  satisfy Rust's orphan rules. Exercise nullable columns, negative values,
  maximum supported server precision, overflow and exact-scale rejection
  against a real MySQL instance. Retain PostgreSQL regression tests.
- Build an optional Arrow adapter around the existing scalar codecs. Map
  32/64/128/256-bit decimal arrays with explicit precision, signed scale,
  validity bitmap and sliced offsets. Test all-null, mixed-null, negative
  scales and per-row range errors against scalar conversion. Benchmark
  complete column conversion with allocation counts.
- Build DataFusion functions and Polars expressions after the array tests.
  Pin compatible backend versions separately. Exercise decimal result
  metadata, null propagation, grouping and overflow in actual queries.

## E6 · Numeric arrays and serialization adapters

After E1, develop each optional adapter independently. For ndarray and
nalgebra, begin with fallible elementwise functions and dot products that
reuse exact reductions where available. Test strided views, shape errors
and cancellation. Record which types meet each upstream trait bound.

For Borsh, rkyv and Schemars use local wrapper types or opt-in impls in
the root crate. Validate invariants when reading archives. Check golden
encodings, malformed archives and generated schemas against real JSON,
including rational strings. Never expose a private heap representation
as a stable wire format.

## E7 · Python bindings

After E1 and exact ratio conversions, build a separate PyO3 extension.
Use integer component exchange for `fractions.Fraction` and tuple fields
for `decimal.Decimal`. Preserve signed zeros, exponents and NaN metadata
where both types support them. Expose precision, rounding and conditions
explicitly. Test with Python's decimal and fractions modules, including
cross-language round trips, inexact traps and large values. Build and
import a wheel in a clean environment. Keep Python and all backend SDKs
out of the core dependency graph.
