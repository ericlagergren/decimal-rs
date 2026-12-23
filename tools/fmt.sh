#!/usr/bin/env bash
# rustfmt's import grouping requires the nightly toolchain.
set -euo pipefail
cargo +"$(cat rust-nightly.txt)" fmt --all "$@"
