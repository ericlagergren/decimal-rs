# What is proved

Run `tools/prove.sh` from the crate root. The [workflow](../.github/workflows/proofs.yml)
pins the Linux x86-64 binaries and Rust toolchains used for these checks.
No verifier is required to build the crate.

| Checker | Code under test | Contract and boundary |
| --- | --- | --- |
| Kani 0.69.0 | [Eight harnesses](../src/proofs.rs) calling production Rust | Checked add and subtract including overflow for every raw operand pair at scale 2 for each signed width. Signed magnitude conversion, Fixed96 range and round trip, all four-word DotNetDecimal representations, the eight rounding decisions, and the digit count for every u128 coefficient. |
| Verus 0.2026.12.20.7c69201 | [Production rounding module](../src/midpoint.rs) | For all unsigned 128-bit numerators and positive divisors, either sign and any mode, the result agrees with the unbounded integer quotient and remainder rule. Given separate parts, the remainder must be less than the divisor. Increment overflow must produce None. |
| Lean 4.19.0 | [Four mathematical lemmas](Rounding.lean) | Nearest-even distance and parity, the sticky bit rule for an even divisor, monotonicity in the residual, and an interval rule at a common quantum. |

Kani uses symbolic bit vectors. The two loops over add and subtract use an
unwind bound of three including the exit check. Scale is a const generic, so
other instantiations are outside these harnesses. Verus checks the Rust source
directly with specifications enabled. As a negative control, changing the
midpoint comparison from `<` to `<=` in a temporary copy failed verification.

The Lean model is handwritten. No Rust extraction or equivalence proof connects
it to the implementation. The interval rule assumes valid lower and upper bounds.
It cannot certify an approximation obtained by taking extra guard digits. A
correct-rounding proof for transcendental functions would also need bounds on
argument reduction, series tails and intermediate errors, plus a way to refine
ambiguous intervals. General big integer arithmetic, decimal scaling, the IEEE
codecs, status propagation and those analytic bounds remain outside the proofs.
