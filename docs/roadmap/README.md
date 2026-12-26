# Development roadmap

Use the [API reference](../../SUPPORT.md) for current behavior. These
notes track the work that grew out of the [original milestone](https://github.com/ericlagergren/numkit/commit/ac33ae7306ca43b14deb5630568621dd5c1bf45b).
Names under **Proposed** are design sketches. They can change before
implementation.

Two examples motivate the work. A fraction just above 1.245 should round
to 1.25 in cents, even when an intermediate decimal would lose the small
excess. An interval that crosses a rounding boundary should tell the
caller that the answer is still uncertain.

## Status by area

| Area | Available now | Proposed work |
| --- | --- | --- |
| [Rational arithmetic](ratios.md) | R1–R3 cover decimal rounding, components, width changes and bounded destinations | R4–R7 cover approximation, binary floats, fused arithmetic and streaming |
| [Decimal formats](decimal.md) | D1 engineering display, fixed-scale increments and product division | D2–D5 extend status reporting, scale selection and streaming. D6 and D7 add rounding modes and IEEE operations |
| [Rust and external systems](ecosystem.md) | E1 Serde and reductions, E2 recurring text for `Rational`, E4 `Finite` and `Total` | Bounded recurring text, E3 literals and traits, E5–E7 integrations, E8 trait coverage and E9 conversions |
| [Numerical guarantees](enclosures.md) | Unique rounding, N1 subdivision, N2 decimal bounds, N4 balls and parts of N7 | Extended domains, error bounds and validated algorithms |
| [Algorithms](algorithms.md) | Means, norms, variance, covariance, `Dual` and `Complex` | A1 compound growth and cash flows, A2 order statistics and regression, A3 pair functions |

[Issue #246](https://github.com/ericlagergren/numkit/issues/246) tracks
kernel performance separately, including squares, transform plans, prepared
divisors and vector instructions.

## Suggested order

1. **Certified powers and logarithms** (N5, N6, then D2). Most other word
   functions already check their error bounds before rounding.
2. **Compound growth and nth roots** (A1 and the root family). Interest
   calculations need both.
3. **Trait coverage** (E8 and the `num-traits` part of E3). Each addition
   is small and independent.
4. **Half-rounding modes** (D6). The work is limited, but the decision must
   precede the first release.

Leave Bessel, zeta, Airy and similar functions until a caller needs them.

## Dependencies

1. **Input and output.** R2 supplies the component view for E3. R3
   supplies direct rounding for callers that need bounded decimals. E2
   extends text conversion without changing the canonical Serde format.
2. **Arithmetic.** R4 supplies endpoint choices for R5. R6 precedes
   mergeable R7 reductions. D3 supplies quotient decisions for D4.
   D5 can develop independently until target-scale finalization.
3. **Numerical guarantees.** N5 starts with exp, then ln and log10.
   N6 supplies bounds for powers and logarithms. D2 attaches native
   conditions. Check status and exactness separately from numerical value.
4. **Applications.** N7 builds on subdivision and enclosures. Keep
   quadrature error separate from decimal rounding. The
   [additional families](enclosures.md#additional-math-packages) each need
   their own domain, resource and accuracy contract. A1 cash flows need
   `compound` first. A2 regression reuses the exact covariance state.

MySQL and Arrow work can proceed independently. Build higher-level query
integrations on tested arrays. Keep optional dependencies out of core
builds and check previously written bytes when a binary format changes.

## Regression checks

Run from the repository root. The individual pages link to focused
tests. [Verification](../../VERIFICATION.md) covers formatting, independent
references and broader feature combinations.

```sh
cargo test --locked --test engineering --test interval_round --test interval_subdivision
cargo check --locked --lib --no-default-features --features serde
cargo test --locked --features serde --test rational_integrations
cargo test --locked --features alloc,serde --test rational_scale --test rational_width --test rational_destinations
cargo test --locked --features alloc,serde --test rational_text --test rational_integrations --test ordered --test enclosures
cargo test --locked --features alloc,serde --doc
```
