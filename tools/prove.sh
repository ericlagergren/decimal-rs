#!/usr/bin/env bash
# Run from the repository root with the versions listed in proofs/README.md.
set -euo pipefail
cargo kani --output-format terse
verus --crate-type lib src/midpoint.rs
lean -DwarningAsError=true proofs/Rounding.lean
