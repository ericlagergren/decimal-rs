# Decimal parity across representations

Keep the current checked, const and core-only paths available. Additive
APIs should share kernels across BID and DPD, preserve the left operand's
encoding for mixed inputs of one width and expose status wherever the
existing family does. D2 through D5 are proposed work packages. D2 uses
[the N6 bounds](enclosures.md). D3 and D5 can start independently.

## D1 · Engineering formatting

Implemented for all ten native BID and DPD types. The `engineering()`
display adapter writes exact text without allocating, using a multiple of
three when an exponent is required. Run `cargo test --locked --test engineering`
for examples including signed zero, diagnostics and padding. Repeat with
`--features alloc` to compare extreme values against
`Decimal::to_engineering_string`.

## D2 · Native power and arbitrary-base logarithm

1. Specify a matrix of GDA power conditions and IEEE logarithm behavior
   before extending the native kernels. Include signaling and quiet NaNs,
   infinities, signed zeros, zero to zero, negative bases, integral exponent
   parity and the logarithm base restrictions. Reuse exact paths for
   powers of ten, small integer exponents and detectable exact roots.
2. Add `pow_round` and `log_base_round` returning a value and `Status`.
   Connect them to `InterchangeContext` through `record` and preserve the
   existing checked `try_pow_round` and `try_log_round` contracts.
3. For inexact results, use N6's bounds in an allocation-free kernel.
   Refine until rounding is decided or the workspace is exhausted. An
   unresolved native result returns quiet NaN with `INSUFFICIENT_STORAGE`.
   Specify GDA's power rounding requirements separately from any stronger
   guarantee offered by a certified API.

Check applicable GDA power vectors and all eight rounding modes against
directed MPFR bounds with independent decimal rounding. Test bases adjacent
to one, cancellation, negative odd powers, overflow, underflow and subnormal
results. Verify each flag, repeated traps in nested scopes and mixed encodings.
Document any unresolved cases and measure core-only stack use.

## D3 · Rounding to increments

Extract a shared decision for rounding the exact number of steps from the
existing `Fixed*` and `Numeric` implementation. A step must be finite and
positive. Use step-count parity for half-even and the last step-count digit
for `ZeroFiveUp`. Compute only the low quotient information needed when
the quotient is very large.

Add `checked_round_to_increment` to runtime scales and `DotNetDecimal`,
`round_to_increment_round` on IEEE words and `round_to_increment` on
both contexts. Specify a representability error or invalid-operation flag
if the selected multiple cannot be stored exactly. Preserve the chosen
multiple and specify the preferred exponent for exact results.

Compare to integer quotient and remainder arithmetic. Test steps of 0.05,
0.25 and 2.5, positive and negative halfway cases, signed zero, tiny steps,
invalid steps and final overflow. In particular, 1.025 and 1.075 at a step
of 0.05 must round half-even to 1.00 and 1.10 respectively.

## D4 · Fused product division and target scales

Use the [R1 single-rounding tests](ratios.md) and D3's quotient decisions.
Keep `checked_mul_div_to` on fixed scales. Extend the operation to runtime
scales with a requested output scale and add `mul_div_round` on IEEE words.
Add `Context::mul_div`, `div_to_scale` and `mul_div_to_scale`. Specify
precision failure when the requested quantum cannot fit, with exact
nonfinite and zero-divisor behavior documented for each family.

Compute the product in a widened coefficient, combine exponents before
expansion and round once from the final remainder. Verify cases where
the product overflows but the quotient fits, subnormal quotients, sign
combinations and a carry at the destination boundary. Include a numerator
just above a midpoint that ordinary division followed by quantization loses.
Cross-check with exact fractions, independent destination rounding and the
existing fixed-scale methods.

## D5 · Streaming sums and dot products

Extend the accumulator design to runtime scales and arbitrary precision.
Offer bounded sparse storage for core-only values and explicit resource
limits for allocation-backed values. Store coefficients by occupied exponent
positions so distant terms do not force dense expansion. For arbitrary
precision, use a borrowed-input interface and context-controlled finalization.
Keep `push`, `add_product`, `merge` and `finish_round` consistent with
the existing families. Add direct target-scale finalization after D4.

Require exact finite accumulation and a single rounding at finalization.
A rejected insertion or merge must leave prior state unchanged. Check empty
results, count overflow, input permutations, partitions, extreme scale gaps,
large products followed by cancellation and recovery after capacity errors.
Compare with exact integer sums and existing slice operations. Record memory
use against occupied positions and input size for each storage policy.
