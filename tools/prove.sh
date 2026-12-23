#!/usr/bin/env bash
# Run from the repository root with the versions listed in proofs/README.md.
set -euo pipefail
rustc -D warnings --edition 2024 --crate-type lib --emit=metadata=- proofs/declets.rs >/dev/null
cargo kani --features alloc --output-format terse
verus --crate-type lib src/midpoint.rs -- -D warnings
lean -DwarningAsError=true proofs/Rounding.lean
