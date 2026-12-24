#!/usr/bin/env bash
# Run from the workspace root. rust-lint.txt pins the toolchain, since each
# release changes the lints. It needs clippy and the wasm32-unknown-unknown target.
set -euo pipefail

export CARGO_BUILD_WARNINGS=deny
export CARGO_TERM_COLOR=never
toolchain=$(cat rust-lint.txt)
log=$(mktemp)
trap 'rm -f "$log"' EXIT

# Some Cargo diagnostics, including unused manifest keys, still exit
# successfully even with build.warnings=deny. Check their headers too.
lint() {
  cargo "+$toolchain" clippy --locked "$@" -- -D warnings 2>&1 | tee "$log"
  if grep -Eq '^warning(:|\[)' "$log"; then
    echo "Unexpected warning from cargo clippy $*" >&2
    exit 1
  fi
}

lint --workspace --all-features --all-targets

# The comparison package enables alloc through feature unification.
# Build the library separately to check each combination on its own.
for features in "" alloc std serde alloc,serde std,serde; do
  for tables in "" large-dpd-tables; do
    flags="$features"
    if [[ -n "$tables" ]]; then
      flags="${flags:+$flags,}$tables"
    fi
    lint -p decimal --all-targets --no-default-features --features "$flags"
    lint -p decimal --all-targets --no-default-features --features "${flags:+$flags,}num-traits"
  done
done

# Each integration also has to build without the others.
for feature in arbitrary bytemuck ctutils diesel postgres-types proptest rand serde_json sqlx zeroize; do
  lint -p decimal --all-targets --no-default-features --features "$feature"
done

client=(--manifest-path tools/noalloc/Cargo.toml --release)
lint "${client[@]}" --target wasm32-unknown-unknown
lint "${client[@]}" --target wasm32-unknown-unknown --features serde
lint "${client[@]}" --features count
