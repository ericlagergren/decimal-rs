#!/usr/bin/env bash
# Usage from the repository root: tools/prove.sh [--alloc-only]
# Requires the versions listed in proofs/README.md.
# --alloc-only skips the second Kani pass, without default features.
set -euo pipefail
if [[ $# -gt 1 || ( $# -eq 1 && "$1" != --alloc-only ) ]]; then
    echo "usage: tools/prove.sh [--alloc-only]" >&2
    exit 2
fi
rustc -D warnings --edition 2024 --crate-type lib --emit=metadata=- proofs/declets.rs >/dev/null
verus --crate-type lib proofs/rounding.rs --edition=2024 -- -D warnings
for proof in proofs/*.lean; do
    lean -DwarningAsError=true "$proof"
done
cargo kani -p numkit --features alloc --output-format terse
if [[ "${1:-}" != --alloc-only ]]; then
    cargo kani -p numkit --no-default-features --output-format terse
fi
