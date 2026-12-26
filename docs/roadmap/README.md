# Decimal and rational roadmap

The first goal is to carry a value from exact input to its final storage
format with one explicit rounding decision. The second is to make numerical
guarantees testable for each operation. Both must work alongside the
existing allocation-free decimal kernels.

The first milestone builds on [ac33ae7](https://github.com/ericlagergren/decimal-rs/commit/ac33ae7306ca43b14deb5630568621dd5c1bf45b).
Later milestones are proposed, with prerequisites and acceptance tests in
each workstream. Names for proposed APIs may change.

## Work assignments

| Workstream | Owner | Implemented in this change | Next review |
| --- | --- | --- | --- |
| [Rational arithmetic](ratios.md) | Ratios | R1. Round once to a signed scale, report discarded digits, inspect decimal termination | R3. Round large fractions directly into bounded destinations |
| [Decimal parity](decimal.md) | Ratios and core maintainer | D1. Write engineering notation on all ten BID and DPD types without allocation | D3. Extend increment rounding beyond compile-time scales |
| [Rational I/O and Rust integrations](ecosystem.md) | Ecosystem | E1. Canonical Serde across five rational types, iterator sums and products on `Rational`, prelude exports | E2. Parse decimal and repeating inputs and stream digits with limits |
| [Validated arithmetic and special functions](enclosures.md) | Enclosures | Unique rounding from finite intervals, magnitude and mignitude | N1 and N2. Interval subdivision and directed arbitrary-precision bounds |

## Implementation order

Work within a row can proceed concurrently where its prerequisites are met.
The integration owner reviews changes to crate exports, dependencies, traits,
feature combinations and shared documentation.

| Milestone | Deliverables | Exit criteria |
| --- | --- | --- |
| 1. First usable APIs | The four implemented items above | The exact value just above 1.245 rounds to 1.25 at two places. Cross-width rational encodings agree. All eight rounding modes pass interval tests. Engineering output matches the arbitrary-precision formatter at format boundaries. |
| 2. Exact input and output | R2–R4, D3, E2–E4, N1–N2 | Round-trip reduced fractions, enforce resource limits on long periods, check narrowing after rounding, and verify containment against exact arithmetic. |
| 3. Arithmetic across formats | R5–R7, D4–D5, N3–N4 | Distinguish exact and simplest binary-float conversions. Test cancellation before range checks and invariance under accumulator merges. Preserve enclosure through endpoint and ball conversion. |
| 4. Verifiable elementary functions | N5 followed by N6 and D2 | Start with `exp`, then `ln` and `log10`. Review each error bound and verify independent directed reference vectors. Report exhaustion when a decision cannot be justified. Prove status and exactness separately. |
| 5. Extended mathematics | N7 and the six [math families](enclosures.md#additional-math-packages) | Start with roots, stable logs, half-turn trig and signed log-gamma. Require documented domains, accuracy and independent tests per function. Gate validated integrals on an integration error bound. |
| Parallel integrations | E5–E7 | Start MySQL and Arrow independently. Build Polars and DataFusion on tested arrays. Check strided numeric arrays, schemas and archives with actual consumers. Verify Python round trips after R2 and R3. |

R2 owns the representation-independent component view and width conversions.
E3 consumes that view and supplies trait and literal support. R7 owns
mergeable rational accumulators, while E1 covers standard iterator traits.
N6 owns the bounds for powers and logarithms and D2 owns the native flags.
These interfaces should each have one implementation.

## Checks for the first milestone

Run the following from the repository root.

```sh
cargo test --locked --test engineering --test interval_round
cargo check --locked --lib --no-default-features --features serde
cargo test --locked --features serde --test rational_integrations
cargo test --locked --features alloc,serde --test rational_scale \
    --test rational_integrations --test interval_round --test engineering
cargo test --locked --features alloc,serde --doc
tools/fmt.sh --check
python3 tools/links.py
```

For later milestones, add independent oracles and regression vectors before
optimizing. Measure allocation and stack use for core-only paths, and compare
both latency and peak memory for promoted ratios. Follow the existing
[verification guide](../../VERIFICATION.md) for broader checks. Keep every
new integration optional. Changes to a published binary format require
compatibility tests against previously written bytes.
