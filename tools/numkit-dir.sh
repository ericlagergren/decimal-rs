#!/usr/bin/env bash
# Benchmarks also run against revisions where the library was at the root.
set -eu
if [[ -f "$1/crates/numkit/Cargo.toml" ]]; then
    echo "$1/crates/numkit"
else
    echo "$1"
fi
