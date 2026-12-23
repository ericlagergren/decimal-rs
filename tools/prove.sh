#!/usr/bin/env bash
# Run from the repository root with the versions listed in proofs/README.md.
set -euo pipefail
rustc -D warnings --edition 2024 --crate-type lib --emit=metadata=- proofs/declets.rs >/dev/null
verus --crate-type lib proofs/rounding.rs --edition=2024 -- -D warnings
for proof in proofs/*.lean; do
    lean -DwarningAsError=true "$proof"
done
cargo kani --features alloc --output-format terse
cargo kani --no-default-features --output-format terse
