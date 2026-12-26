# Rational arithmetic and conversions

The rational workstream owns the kernels and their arithmetic tests. The Rust
integration workstream owns public trait implementations, literals and text
formats. Each section describes the implementation or proposed scope.

## R1 · Direct decimal rounding

Implemented in [scale.rs](../../src/rational/scale.rs), behind `alloc`.
`Rational::decimal_places` returns the nonrepeating length and a termination
flag. `is_terminating` reads the same flag. Neither expands the decimal.
`to_decimal_scale(scale, mode)` returns the decimal and flags after a single
rounding decision. It preserves negative zero for a negative input that rounds
to zero. Use a negative scale for tens, hundreds or larger units. Absolute
scale and output precision are capped at `MAX_PRECISION`.

Run `cargo test --locked --features alloc --test rational_scale`. The regression
`1.245 + 1/(3*10^100)` must round half-even directly to `1.25` at scale two.
A 34-digit intermediate gives `1.24`. The tests also cover a promoted denominator,
all eight modes, signed scales and extreme scale rejection.

## R2 · Component access and width changes

Can run alongside R3 and R4. Share [E3's read-only component view](ecosystem.md)
for width changes, avoiding copies of large integers when a range check
already rules out the conversion. Supply
lossless widening and checked narrowing among `Rational32`, `Rational64`,
`Rational128`, `Rational256` and `Rational`. Coordinate `From` and `TryFrom`
with the integration workstream. Test signed minima, full unsigned denominator
ranges, zero and values just outside each destination. Verify that every
widening round-trips and that the core-only path allocates nothing.

## R3 · Bounded decimal destinations

Implemented for all 21 bounded decimal types with `alloc`.
`from_big_rational_round(&ratio, mode)` returns a value and destination
flags. `from_big_rational_exact(&ratio)` rejects loss of precision. The
existing `Rational256` entry points still support constant evaluation.

The widest destination has 77 coefficient digits. The [quotient helper](../../src/rational/scale.rs)
keeps 78 digits toward zero and a bit for any remaining nonzero tail.
The destination chooses its scale and rounds once. This also covers
subnormals and carries across a scale boundary.

Run `cargo test --locked --features alloc --test rational_destinations`.
The tests compare all eight modes with the native path, exercise 256-bit
range endpoints, and check large ratios against integer division and
IEEE contexts.

## R4 · Approximation and continued fractions

Add `from_continued_fraction` using exact convergent recurrences. Accept a
signed first term and positive subsequent terms. Reject empty inputs and
invalid tails. Document the finite-input requirement and provide a term
budget for untrusted iterators. Add `limit_denominator_big` with a positive
`BigUint` cap, reusing the existing bounded search. Generalize
`simplest_between` to accept open and closed endpoints for R5.

Test round trips for positive and negative values, alternate final-one
expansions, caps above 64 bits and the entire unsigned denominator range.
Compare small search spaces with exhaustive enumeration, including ties.

## R5 · Binary floats

After R4, support three separate operations for both binary32 and binary64.

- Decode an exact finite float from its significand and exponent. Map both
  signed zeros to canonical zero and reject nonfinite values.
- Recover the simplest round-tripping rational from the exact interval
  between adjacent rounding midpoints. Include midpoint endpoints only when
  the target wins the tie. Handle subnormals and the overflow threshold.
- Round an exact rational directly into the target binary significand and
  report exactness and direction. Document supported binary rounding modes.

Check finite bit-pattern round trips, powers of two, the normal/subnormal
boundary, overflow, and the exact and simplest interpretations of `0.1_f64`.
Use MPFR as an independent rounding oracle and exhaustive small denominator
searches to test minimality.

## R6 · Fused arithmetic

After R2, add checked multiply-add, multiply-subtract, multiply-divide,
`cmp_products` and sums and differences of two products. Cancel factors
and reduce the exact result before checking the destination. Apply any
`RationalContext` budget once at the end. Size scratch space from a proven
bound on the unreduced expression, including carry bits. Start with the
allocation-backed reference, then specialize each bounded type.

Verify against Python Fraction and the allocation-backed implementation.
Include a signed maximum multiplied by two and then reduced by that same
maximum, common denominators, zero divisors and exact cancellation. Measure
stack use for the widest allocation-free implementation.

## R7 · Reductions and reusable destinations

After R6, extend [E1's iterator reductions](ecosystem.md) with mergeable
accumulators for exact sums, products and dot products. Start with arbitrary
precision. Specify a capacity error for bounded workspaces and ensure a
failed update leaves the prior state intact.
Reuse buffers through destination methods modeled on `DecimalBuffer`.
Test empty identities, mismatched lengths, partition and merge invariance,
permutations and cancellation across partitions. Compare allocations and
time for owned, borrowed and reused destinations on the
[existing rational corpus](../../comparison/rational/README.md).
