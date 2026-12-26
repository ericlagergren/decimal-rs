# Rational arithmetic and conversions

The rational workstream owns the kernels and their arithmetic tests. The Rust
integration workstream owns public trait implementations, literals and text
formats. Each section describes the implementation or proposed scope.

## R1 · Direct decimal rounding

Implemented in [scale.rs](../../crates/numkit/src/rational/scale.rs), behind `alloc`.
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

Implemented in [convert.rs](../../crates/numkit/src/rational/convert.rs) and
[components.rs](../../crates/numkit/src/rational/big/components.rs). Use `From` to widen
and `TryFrom` to narrow between any two rational widths. Conversions keep
the reduced fraction exactly. A numerator or denominator that does not
fit returns `ConversionError::Range`. All bounded conversions work with
only `core`. With `alloc`, narrowing accepts either `Rational` or `&Rational`
and checks the inline storage limit before copying any components.

```rust
use numkit::{Rational32, Rational64, Rational256};

let x = Rational32::new(i32::MIN, u32::MAX)?;
let wide = Rational256::from(x);
let middle = Rational64::try_from(wide)?;
assert_eq!(Rational32::try_from(middle)?, x);
# Ok::<(), numkit::ConversionError>(())
```

Use `Rational::is_sign_negative` with `numerator_limbs` and
`denominator_limbs` for allocation-free inspection. Both iterators return
unsigned magnitude words in base 2⁶⁴, least significant first, with no high
zero padding. Zero has an empty numerator. Use `into_parts` to consume a
value and recover the signed `BigInt` numerator and positive `BigUint`
denominator, reusing existing big-integer buffers where available.

Run `cargo test --locked --test rational_width` with and without
`--features alloc` for signed minima, full unsigned denominators, width
boundaries, round trips and component access across storage transitions.
The [allocation counter](../../tools/noalloc/src/main.rs) covers checked
narrowing, widening and limb iteration.

## R3 · Bounded decimal destinations

Implemented for all 21 bounded decimal types with `alloc`.
`from_big_rational_round(&ratio, mode)` returns a value and destination
flags. `from_big_rational_exact(&ratio)` rejects loss of precision. The
existing `Rational256` entry points still support constant evaluation.

The widest destination has 77 coefficient digits. The [quotient helper](../../crates/numkit/src/rational/scale.rs)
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
[existing rational corpus](../../crates/comparison/rational/README.md).
